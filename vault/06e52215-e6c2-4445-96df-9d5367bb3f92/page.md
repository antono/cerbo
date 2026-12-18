# Search by Meaning

← [Concepts](cerbo:///341a2c9f-a428-4546-8abf-5b0788092ba9)

**[Search by meaning]{schema:DefinedTerm}** (semantic search) finds a [Page](cerbo:///e3e19ec8-b687-48f4-8fba-3e258fd0e7c4) by what it is about, not by the exact words it contains, and it works in any language.

> **In plain words:** [Cerbo]{schema:SoftwareApplication} turns each note into a list of numbers that describes its meaning, called an *[embedding]{schema:DefinedTerm}*. Notes with similar meaning get similar numbers, so a question in Russian can find a note written in English.

## Key facts

- Uses the [multilingual-e5-small]{schema:SoftwareApplication} model (about 490 MB) from [Hugging Face]{schema:Organization}, downloaded once and run **on your machine**.
- Turn it on with **Enable** in the right sidebar, or with `cerbo index --embeddings`.
- Shows **similar notes** next to each page, and gives agents their `search_semantic` tool, which is their main way to recall.
- Text search (`search_text`) is still the right tool for exact words, names and codes.

## In the tutorial

- [7. Search by Meaning](cerbo:///af85cd22-73ce-4be2-9cd0-a49d69d26415)
