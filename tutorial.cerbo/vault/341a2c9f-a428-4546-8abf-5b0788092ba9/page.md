# Concepts

The key ideas of [Cerbo]{schema:SoftwareApplication}, one page each. Every concept page has a short definition, an "in plain words" explanation, the key facts, and links to the [Cerbo Tutorial](cerbo:///0e360eba-5a4d-4b72-9367-054ba81520ad) pages where it is used. The term each page defines is annotated as a `schema:DefinedTerm`.

## 📄 Notes and structure

| Concept | In one line |
|---------|-------------|
| [Vault](cerbo:///0eee6ec5-6f8b-4075-a07a-2a2562e26d42) | One knowledge base: a folder of pages on your disk |
| [Page](cerbo:///e3e19ec8-b687-48f4-8fba-3e258fd0e7c4) | A [Markdown]{schema:ComputerLanguage} note with a title and a permanent ID |
| [UUID](cerbo:///9af37537-344e-44c7-a2a9-e1a53ade225c) | The permanent ID of every object |
| [Link](cerbo:///91ec057e-4b8c-4603-8731-672d4e1648d7) | `[title](cerbo:///<uuid>)`, which never breaks |
| [Backlinks](cerbo:///1ed27336-6f65-4cd1-b878-4d918f20e998) | The pages that link *to* this one |
| [Folder](cerbo:///f4b2d001-939c-4446-877e-965e7003c504) | Where a page lives in the tree |
| [View](cerbo:///8a4c72d4-f29f-4a01-b85b-a215ec34090a) | An extra sidebar tree for one task |
| [Database](cerbo:///95417a6b-6fb5-49d0-98d2-7867e21a7825) | Tables of typed rows |
| [Canvas](cerbo:///94c100d6-d700-4c79-a7e2-49408f64db24) | A board of cards and arrows |
| [Trash](cerbo:///ccf5b563-0b29-4989-8822-a20d87165457) | Where deleted objects go, ready to restore |
| [Git Sync](cerbo:///1bcef174-7fda-4ab1-a414-fd0c5f6c9674) | History and sync for the whole vault with [Git]{schema:SoftwareApplication} |

## 🤖 Agents

| Concept | In one line |
|---------|-------------|
| [Agent](cerbo:///1ed35740-a914-42a4-86c4-ad3beb1f242b) | An AI assistant that works on your vault |
| [Agilo](cerbo:///07cf5cf5-82eb-4d60-8809-074236c402c7) | The agent built into Cerbo |
| [MCP](cerbo:///076f8d88-af45-40d4-b4fe-cb037e862aee) | The protocol agents use to talk to Cerbo |
| [Memory](cerbo:///811f9743-2ba5-497e-a3ea-5c52be3e881a) | What an agent remembers, stored in the vault |
| [Chat Context](cerbo:///3d8e7ab8-42cb-43ca-9ed5-bf785520b176) | What you attach to a message for the agent |
| [Permission Level](cerbo:///8f55780c-4c6b-4f15-bb2c-bf147e2ffb3f) | Read-only, Approve or Auto |
| [Approval](cerbo:///243eb146-4264-4521-9ddd-b2bc2f9972e8) | Your yes or no to an agent's change |
| [Sandbox](cerbo:///50cc0e34-e932-4b2f-bdd0-a7129fb8fbac) | The closed room an agent runs in |
| [Host Access](cerbo:///5728a52a-ad1d-4501-ab94-03d349e0eac2) | 🔴 Letting an agent reach chosen folders outside the vault |

## 🧠 Meaning and search

| Concept | In one line |
|---------|-------------|
| [Knowledge Graph](cerbo:///7d63f6ae-dcbb-448c-8abe-ee96f987082a) | The network of facts built from your notes |
| [Annotation](cerbo:///04b567d3-b3ab-4f91-b257-77700c0b4a5d) | `[Berlin]{schema:Place}`: giving text a type |
| [Vocabulary](cerbo:///ac3bf1f3-0282-4959-9364-898cdc283c8e) | A set of types, such as [schema.org]{schema:DefinedTermSet} |
| [Search by Meaning](cerbo:///06e52215-e6c2-4445-96df-9d5367bb3f92) | Finding notes by idea, in any language |
| [SPARQL](cerbo:///5f7646e1-2d97-4372-a32f-95524627aea6) | 🔴 The query language of the graph |

## How they fit together

```mermaid
flowchart TB
    V[Vault] --> P[Page]
    P --> U[UUID]
    P --> L[Link] --> B[Backlinks]
    P --> F[Folder]
    P --> AN[Annotation] --> VO[Vocabulary]
    L --> KG[(Knowledge Graph)]
    AN --> KG
    KG --> SP[SPARQL] --> VW[View]
    P --> SM[Search by Meaning]
    AG[Agent] -- MCP --> V
    AG --> ME[Memory] --> V
    PL[Permission Level] --> AP[Approval]
    AG -. limited by .-> PL
    AG -. runs in .-> SB[Sandbox]
```

Back to the vault [Index](cerbo:///6361b1e9-33c8-45e4-bdc6-7b396ce8f8c8).
