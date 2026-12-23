# `reference` folder is READ ONLY!

Never edit anything in this folder. It doesn't change the browser, and change-browse writes the
folder again at every start, so your edits are lost.

To change a built-in mod or theme, copy it into `configs/<the config in use>/mods/` or `themes/` in the folder above, and edit it there. `settings.json` there names the config in use.

To change `configs/default-modern/`, copy all of it into `configs/` in the folder above, under another name, such as `custom`. Set `"config": "custom"` in `settings.json` there, and edit the copy.

`check` also uses the types in it to find mistakes in mods.
