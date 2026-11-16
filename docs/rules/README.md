# Comprehensive Rules (local only)

The Magic: The Gathering Comprehensive Rules text is owned by Wizards of the Coast.
It is not committed to this repository.
Everything in this folder except this file is ignored by git.

## Get the rules text

Find the current TXT link on https://magic.wizards.com/en/rules and download it into this folder.
The version this project was planned against is effective November 6, 2026:

```
curl -L -o docs/rules/MagicCompRules-20261106.txt "https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt"
```

Code and tests refer to rules by number only, for example `704.5a`.
Do not paste rule text into source files, tests or docs.
