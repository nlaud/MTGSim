# Comprehensive Rules (local only)

The Magic: The Gathering Comprehensive Rules text is owned by Wizards of the Coast.
It is not committed to this repository.
Everything in this folder except this file is ignored by git.

## Get the rules text

Run the update task from the repository root:

```sh
cargo xtask rules-update
```

The task discovers the latest rules release on the Wizards rules page, downloads it into this directory, and displays a summary diff if an earlier version exists.

You can also download a rules text file manually as a fallback.
Find the current TXT link on https://magic.wizards.com/en/rules and download it into this folder.
The version this project was planned against is effective November 6, 2026:

```sh
curl -L -o docs/rules/MagicCompRules-20261106.txt "https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt"
```

Code and tests refer to rules by number only, for example `704.5a`.
Do not paste rule text into source files, tests or docs.
