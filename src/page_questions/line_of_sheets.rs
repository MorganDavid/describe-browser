//! One sheet of the browser's own questions on the window at a time: whether a terminal may use
//! a site, or do anything in a page, and whether a site mod may run a program. macOS would queue
//! a second sheet out of sight, where it can't be closed and its time to answer would run. First
//! come, first served.

use futures::{FutureExt as _, channel::oneshot, select_biased};
use gpui::BackgroundExecutor;
use std::{
    cell::RefCell,
    collections::VecDeque,
    future::Future,
    pin::Pin,
    rc::Rc,
    task::{Context, Poll},
    time::Duration,
};

/// Shared by every box that shows a sheet. Cloning it gives the same line.
#[derive(Clone, Default)]
pub struct LineOfSheets {
    state: Rc<RefCell<StateOfTheLine>>,
}

#[derive(Default)]
struct StateOfTheLine {
    /// Whether a question has the sheet now, or is about to show it.
    is_taken: bool,
    /// The questions that wait for it, oldest first. One that gave up has dropped its receiver.
    waiting: VecDeque<oneshot::Sender<()>>,
}

/// The right to show one sheet. Keep it while the sheet is open: dropping it gives the turn to
/// the next question in line.
pub struct TurnAtTheSheet {
    line: LineOfSheets,
}

impl Drop for TurnAtTheSheet {
    fn drop(&mut self) {
        self.line.pass_the_turn_on();
    }
}

impl LineOfSheets {
    /// Waits for this question's turn, for up to `longest_wait_in_line`. `None` if that ran out.
    /// The question's own time to answer starts only once it has its turn and shows its sheet.
    pub async fn wait_for_a_turn(
        &self,
        longest_wait_in_line: Duration,
        executor: &BackgroundExecutor,
    ) -> Option<TurnAtTheSheet> {
        let mut turn = self.join_the_line().fuse();
        let mut too_late = executor.timer(longest_wait_in_line).fuse();
        select_biased! {
            turn = turn => return Some(turn),
            _ = too_late => {},
        }
        // The question before may end at this same moment, and give it the turn: it goes first.
        YieldOnce { has_yielded: false }.await;
        turn.now_or_never()
    }

    fn join_the_line(&self) -> WaitingInLine {
        let mut state = self.state.borrow_mut();
        if !state.is_taken {
            state.is_taken = true;
            return WaitingInLine {
                line: self.clone(),
                turn: None,
                is_turn_given: false,
            };
        }
        let (turn, receiver) = oneshot::channel();
        state.waiting.push_back(turn);
        WaitingInLine {
            line: self.clone(),
            turn: Some(receiver),
            is_turn_given: false,
        }
    }

    fn pass_the_turn_on(&self) {
        let mut state = self.state.borrow_mut();
        while let Some(next) = state.waiting.pop_front() {
            if next.send(()).is_ok() {
                return;
            }
        }
        state.is_taken = false;
    }
}

/// Lets every other task that is ready run first.
struct YieldOnce {
    has_yielded: bool,
}

impl Future for YieldOnce {
    type Output = ();

    fn poll(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<()> {
        if self.has_yielded {
            return Poll::Ready(());
        }
        self.has_yielded = true;
        cx.waker().wake_by_ref();
        Poll::Pending
    }
}

/// Ready with the turn once it comes. Dropped after the turn came but before it was taken, it
/// passes the turn on, so that the line never stops.
struct WaitingInLine {
    line: LineOfSheets,
    /// `None` once it has the turn.
    turn: Option<oneshot::Receiver<()>>,
    /// Then the [`TurnAtTheSheet`] passes it on.
    is_turn_given: bool,
}

impl Future for WaitingInLine {
    type Output = TurnAtTheSheet;

    fn poll(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<TurnAtTheSheet> {
        if let Some(turn) = self.turn.as_mut() {
            match turn.poll_unpin(cx) {
                Poll::Pending => return Poll::Pending,
                // The line never drops a sender that still has a receiver.
                Poll::Ready(_) => self.turn = None,
            }
        }
        self.is_turn_given = true;
        Poll::Ready(TurnAtTheSheet { line: self.line.clone() })
    }
}

impl Drop for WaitingInLine {
    fn drop(&mut self) {
        if self.is_turn_given {
            return;
        }
        match self.turn.as_mut() {
            // It had the turn, and never took it.
            None => self.line.pass_the_turn_on(),
            Some(turn) => {
                if let Ok(Some(())) = turn.try_recv() {
                    self.line.pass_the_turn_on();
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::TestAppContext;
    use std::cell::RefCell;

    #[gpui::test]
    async fn one_turn_at_a_time_first_come_first_served(cx: &mut TestAppContext) {
        let line = LineOfSheets::default();
        let order: Rc<RefCell<Vec<&str>>> = Rc::default();
        let turns: Rc<RefCell<Vec<TurnAtTheSheet>>> = Rc::default();
        for name in ["first", "second", "gives up", "third"] {
            let (line, order, turns) = (line.clone(), order.clone(), turns.clone());
            let executor = cx.executor();
            let longest = match name {
                "gives up" => Duration::from_secs(5),
                _ => Duration::from_secs(600),
            };
            cx.foreground_executor()
                .spawn(async move {
                    match line.wait_for_a_turn(longest, &executor).await {
                        Some(turn) => {
                            order.borrow_mut().push(name);
                            turns.borrow_mut().push(turn);
                        }
                        None => order.borrow_mut().push("waited too long"),
                    }
                })
                .detach();
        }
        cx.run_until_parked();
        assert_eq!(*order.borrow(), ["first"]);
        cx.executor().advance_clock(Duration::from_secs(10));
        assert_eq!(*order.borrow(), ["first", "waited too long"]);
        turns.borrow_mut().clear();
        cx.run_until_parked();
        assert_eq!(*order.borrow(), ["first", "waited too long", "second"]);
        turns.borrow_mut().clear();
        cx.run_until_parked();
        assert_eq!(*order.borrow(), ["first", "waited too long", "second", "third"]);
        turns.borrow_mut().clear();
        // Free again: the next one has it at once.
        let executor = cx.executor();
        let turn = line.wait_for_a_turn(Duration::ZERO, &executor).now_or_never();
        assert!(turn.flatten().is_some());
    }
}
