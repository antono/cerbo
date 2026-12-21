# Search by Meaning

← [Concepts](cerbo:///341a2c9f-a428-4546-8abf-5b0788092ba9)

**[Search by meaning]{schema:DefinedTerm}** (semantic search) finds a [Page](cerbo:///e3e19ec8-b687-48f4-8fba-3e258fd0e7c4) by what it is about, not by the exact words it contains, and it works in any language.

> **In plain words:** [Cerbo]{schema:SoftwareApplication} turns each note into a list of numbers that describes its meaning, called an *[embedding]{schema:DefinedTerm}*. Notes with similar meaning get similar numbers, so a question in Russian can find a note written in English.

## Key facts

- Uses the [multilingual-e5-small]{schema:SoftwareApplication} model (about 490 MB) from [Hugging Face]{schema:Organization}, downloaded once and run **on your machine**.
- Turn it on with **Enable** in the right sidebar, or with `cerbo index --embeddings`.
- Shows **similar notes** next to each page.
- **Hybrid search**, the default for `cerbo search` and the agents' `search_hybrid` tool, joins it with word search, so exact names and codes are found as well as ideas.
- `search_semantic` (meaning only) and `search_text` (exact words only) remain for when you need one of them.

## In the tutorial

- [7. Search by Meaning](cerbo:///af85cd22-73ce-4be2-9cd0-a49d69d26415)