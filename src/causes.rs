//! What led to a change: who asked for it, and which steps of mods came before. The
//! browser passes it on without looking inside, so that a chain of mods that set each
//! other off can be noticed and stopped. See plans/12-hooks-plan.md#rules.

use std::{cell::Cell, rc::Rc};

/// A chain of events and actions may have this many steps. The next change that it asks
/// for is refused.
const MOST_STEPS: usize = 16;
/// How many changes one beginning may lead to, not counting those of its first step.
/// Without this, a mod that opens two tabs for each one would open 65,536 of them
/// before it has made [`MOST_STEPS`].
const MOST_LATER_CHANGES: usize = 250;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Asker {
    /// You, with a shortcut, or the browser itself.
    Browser,
    /// A website.
    Page,
    /// The mod with this ID.
    Mod(Rc<str>),
}

/// Who asked for a change, and what that came from.
#[derive(Clone, Debug)]
pub struct Cause {
    pub asker: Asker,
    chain: Chain,
}

/// The events and actions of data mods that led to something, oldest first.
#[derive(Clone, Debug, Default)]
pub struct Chain {
    steps: Vec<Rc<str>>,
    /// Shared by everything that has the same beginning.
    later_changes: Rc<Cell<usize>>,
}

impl Cause {
    pub fn browser() -> Self {
        Self::beginning_with(Asker::Browser)
    }

    pub fn page() -> Self {
        Self::beginning_with(Asker::Page)
    }

    /// For a mod that wasn't set off by anything but you, such as with a click.
    pub fn view_mod(mod_id: &str) -> Self {
        Self::beginning_with(Asker::Mod(mod_id.into()))
    }

    /// For a data mod, while it handles the last step of `chain`.
    pub fn data_mod(mod_id: &str, chain: Chain) -> Self {
        Self {
            asker: Asker::Mod(mod_id.into()),
            chain,
        }
    }

    fn beginning_with(asker: Asker) -> Self {
        Self {
            asker,
            chain: Chain::default(),
        }
    }

    pub fn chain(&self) -> &Chain {
        &self.chain
    }
}

impl Chain {
    /// The same chain, with one more step: this mod handles this event or action.
    pub fn with_step(&self, mod_id: &str, handles: &str) -> Self {
        let mut longer = self.clone();
        longer.steps.push(format!("{mod_id} ({handles})").into());
        longer
    }

    /// Call this before each change that a step asks for. Fails if mods seem to set
    /// each other off without end, and says which.
    pub fn count_change(&self) -> Result<(), String> {
        let later_changes = self.later_changes.get();
        if self.steps.len() < MOST_STEPS && later_changes < MOST_LATER_CHANGES {
            if self.steps.len() > 1 {
                self.later_changes.set(later_changes + 1);
            }
            return Ok(());
        }
        let mut involved: Vec<&str> = Vec::new();
        for step in &self.steps {
            if !involved.contains(&&**step) {
                involved.push(step);
            }
        }
        Err(format!(
            "this was refused, because mods set each other off again and again: {}. Each \
             change that they ask for leads to another event",
            involved.join(", ")
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_long_chain_is_refused_and_names_its_mods_once() {
        let mut chain = Chain::default();
        for step in 0..MOST_STEPS {
            assert!(chain.count_change().is_ok(), "{step}");
            let mod_id = ["ping", "pong"][step % 2];
            chain = chain.with_step(mod_id, "tab.onOpen");
        }
        let error = chain.count_change().unwrap_err();
        assert!(
            error.contains(": ping (tab.onOpen), pong (tab.onOpen). "),
            "{error}"
        );
    }

    #[test]
    fn a_wide_chain_is_refused_but_one_step_may_change_a_lot() {
        let first = Chain::default().with_step("cleaner", "closeAll");
        for _ in 0..10 * MOST_LATER_CHANGES {
            first.count_change().unwrap();
        }
        // They share a beginning, so they share the limit.
        let later = [
            first.with_step("a", "tab.onClose"),
            first.with_step("b", "tab.onClose"),
        ];
        for change in 0..MOST_LATER_CHANGES {
            later[change % 2].count_change().unwrap();
        }
        assert!(later[0].count_change().is_err());
        assert!(first.count_change().is_err());
        let another = Chain::default().with_step("cleaner", "closeAll");
        assert!(another.count_change().is_ok());
    }
}
