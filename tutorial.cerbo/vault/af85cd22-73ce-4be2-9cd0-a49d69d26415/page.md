# 7. Search by Meaning

← [Cerbo Tutorial](cerbo:///0e360eba-5a4d-4b72-9367-054ba81520ad) · 📖 Concepts: [Search by Meaning](cerbo:///06e52215-e6c2-4445-96df-9d5367bb3f92)

Text search finds **exact words**. [Semantic search](cerbo:///06e52215-e6c2-4445-96df-9d5367bb3f92) finds **ideas**, in any language. A note about "a trip to [Berlin]{schema:Place}" is found by a query in [Russian]{schema:Language}, even though the two share no words.

> **In plain words:** [Cerbo]{schema:SoftwareApplication} turns every page into a list of numbers that describes what it is about (an "[embedding]{schema:DefinedTerm}"). Pages with similar meaning get similar numbers.

Cerbo combines both. **Hybrid search**, the default, ranks the pages twice, by their words and by their meaning, and merges the two lists. So an exact name, a model number or a rare word is found, and so is a page that says the same thing in other words. Word search knows Russian and English word forms (`анализатора` finds `анализатор`), and a text in double quotes must match exactly.

This is the [agent's](cerbo:///1ed35740-a914-42a4-86c4-ad3beb1f242b) main way to recall things: when you ask "what did I decide about the trip?", it uses `search_hybrid` to find the right notes.

## In the desktop app

`Ctrl+P` searches the titles of pages and other objects. Start the query with `?` (or press the **Text** button) to search the text of pages: each hit shows the section it was found in and a snippet. An empty search box lists first what you recently opened from search on this device. **Clear search history** in the command list (`Ctrl+Shift+P`) forgets them.

## Turning it on

Word search needs nothing: its index is built for every vault. Search by meaning needs **embeddings**. In the desktop app, press **Enable** in the **Links** tab of the right sidebar. Each page then shows its most similar notes with a score. From the terminal:

```bash
cerbo index --embeddings                      # once per vault: compute embeddings
cerbo search "поездка в Берлин"               # hybrid: words and meaning
cerbo search --mode words '"Model 137"'       # exact words only
cerbo search --mode meaning "trip to Berlin"  # meaning only
cerbo search --annotated schema:Place "trip"  # only pages that mention a place
cerbo similar <uuid> --limit 5                # pages most like this one
```

Without embeddings, hybrid search falls back to words alone and says so. A long page is split into sections, each embedded on its own, so a passage deep in a long note can still be found.

## Privacy

- The model ([multilingual-e5-small]{schema:SoftwareApplication}, about 490 MB) is downloaded once from [Hugging Face]{schema:Organization} into your user cache.
- It runs **on your machine**, so your text never leaves it for search. (The chat agent itself uses whatever model provider you chose for it.)
- Set `CERBO_MODEL_DIR` to use a local copy without network access.

Pages changed since their last embedding are embedded again before each search. Pages whose similarity stands out from the vault's usual level (Cerbo measures it for each vault) are linked with `cerbo:similarTo` inside the [knowledge graph](cerbo:///7d63f6ae-dcbb-448c-8abe-ee96f987082a), so [SPARQL](cerbo:///5f7646e1-2d97-4372-a32f-95524627aea6) can use that link too.