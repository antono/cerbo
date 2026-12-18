# 7. Search by Meaning

← [Cerbo Tutorial](cerbo:///0e360eba-5a4d-4b72-9367-054ba81520ad)

Text search finds **exact words**. Semantic search finds **ideas**, in any language. A note about "a trip to Berlin" is found by a query in Russian, even though the two share no words.

> **In plain words:** Cerbo turns every page into a list of numbers that describes what it is about (an "embedding"). Pages with similar meaning get similar numbers.

This is the agent's main way to recall things: when you ask "what did I decide about the trip?", it uses `search_semantic` to find the right notes.

## Turning it on

In the desktop app, press **Enable** in the right sidebar. Each page then shows its most similar notes with a score. From the terminal:

```bash
cerbo index --embeddings              # once per vault: compute embeddings
cerbo search "поездка в Берлин"       # pages about a trip to Berlin
cerbo similar <uuid> --limit 5        # pages most like this one
```

## Privacy

- The model (`multilingual-e5-small`, about 490 MB) is downloaded once into your user cache.
- It runs **on your machine**, so your text never leaves it for search. (The chat agent itself uses whatever model provider you chose for it.)
- Set `CERBO_MODEL_DIR` to use a local copy without network access.

Pages changed since their last embedding are embedded again before each search. Pages with a similarity of at least 0.80 are linked with `cerbo:similarTo` inside the index, so SPARQL can use that link too.
