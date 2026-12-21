# 7. Search by Meaning

← [Cerbo Tutorial](cerbo:///0e360eba-5a4d-4b72-9367-054ba81520ad) · 📖 Concepts: [Search by Meaning](cerbo:///06e52215-e6c2-4445-96df-9d5367bb3f92)

Text search finds **exact words**. [Semantic search](cerbo:///06e52215-e6c2-4445-96df-9d5367bb3f92) finds **ideas**, in any language. A note about "a trip to [Berlin]{schema:Place}" is found by a query in [Russian]{schema:Language}, even though the two share no words.

> **In plain words:** [Cerbo]{schema:SoftwareApplication} turns every page into a list of numbers that describes what it is about (an "[embedding]{schema:DefinedTerm}"). Pages with similar meaning get similar numbers.

This is the [agent's](cerbo:///1ed35740-a914-42a4-86c4-ad3beb1f242b) main way to recall things: when you ask "what did I decide about the trip?", it uses `search_semantic` to find the right notes.

## Turning it on

In the desktop app, press **Enable** in the right sidebar. Each page then shows its most similar notes with a score. From the terminal:

```bash
cerbo index --embeddings              # once per vault: compute embeddings
cerbo search "поездка в Берлин"       # pages about a trip to Berlin
cerbo similar <uuid> --limit 5        # pages most like this one
```

## Privacy

- The model ([multilingual-e5-small]{schema:SoftwareApplication}, about 490 MB) is downloaded once from [Hugging Face]{schema:Organization} into your user cache.
- It runs **on your machine**, so your text never leaves it for search. (The chat agent itself uses whatever model provider you chose for it.)
- Set `CERBO_MODEL_DIR` to use a local copy without network access.

Pages changed since their last embedding are embedded again before each search. Pages with a similarity of at least 0.80 are linked with `cerbo:similarTo` inside the [knowledge graph](cerbo:///7d63f6ae-dcbb-448c-8abe-ee96f987082a), so [SPARQL](cerbo:///5f7646e1-2d97-4372-a32f-95524627aea6) can use that link too.
