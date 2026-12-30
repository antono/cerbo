# Cerbo Tutorial

[Cerbo]{schema:SoftwareApplication} ([Esperanto]{schema:Language} for "brain") is an **[AI-native knowledge base]{schema:DefinedTerm}**: a local-first [Markdown]{schema:ComputerLanguage} wiki with a [knowledge graph](cerbo:///7d63f6ae-dcbb-448c-8abe-ee96f987082a) underneath, designed as a **memory layer for AI [agents](cerbo:///1ed35740-a914-42a4-86c4-ad3beb1f242b)**. You and your agents share one [vault](cerbo:///0eee6ec5-6f8b-4075-a07a-2a2562e26d42). The agent searches, links, writes and [remembers](cerbo:///811f9743-2ba5-497e-a3ea-5c52be3e881a), and you read, [approve](cerbo:///243eb146-4264-4521-9ddd-b2bc2f9972e8) and own everything as plain files on your disk.

The topics are grouped by level. Start with **Basic**, which is enough for everyday work with an agent.

> 📖 Unfamiliar word? Every key idea has its own page in [Concepts](cerbo:///341a2c9f-a428-4546-8abf-5b0788092ba9).

## 🟢 Basic

| # | Topic | What you learn |
|---|-------|----------------|
| 1 | [Core Concepts](cerbo:///ef0baea4-b6b8-4511-bd35-d4d06666c2d2) | Why AI-native, the memory layer, pages, links, annotations |
| 2 | [Getting Started](cerbo:///5231411a-0944-43af-ba0b-db0f663ea3ef) | Talking to an agent in the app: permissions, context, approvals |
| 3 | [AI Agents and MCP](cerbo:///1b051d69-606b-42d6-b02b-fc3e117f8156) | Memories, connecting your own agent, levels, tools, sandbox |
| 4 | [Links and Backlinks](cerbo:///012a4b34-4545-4f27-ada7-e0756c95dcdf) | Linking pages that never break |
| 5 | [Tips and Cheat Sheet](cerbo:///14b834c3-edc6-43b0-b9c5-7870820d4167) | Saving time and a one-page summary |

## 🟡 Medium

| # | Topic | What you learn |
|---|-------|----------------|
| 6 | [Annotations](cerbo:///ad5a3acc-9733-4d25-a28d-46a661680af7) | Giving words a type: `[Berlin]{schema:Place}` |
| 7 | [Search by Meaning](cerbo:///af85cd22-73ce-4be2-9cd0-a49d69d26415) | Finding ideas in any language, offline |
| 8 | [Views and Databases](cerbo:///c4fdafb7-a0ab-4515-8060-e870a2fa2ae3) | Sidebars for tasks; tables of typed rows; boards of cards |
| 9 | [Git Sync](cerbo:///d8ba3fdd-cfe7-4afe-928a-3a3e0e2c1bdd) | History, sync, and a safety net for agent work |

## 🔴 Advanced

| # | Topic | What you learn |
|---|-------|----------------|
| 10 | [SPARQL Queries](cerbo:///67942c2b-43a1-4b20-9445-4f2dcb658212) | Writing structured queries over the knowledge graph |

## Learning path

```mermaid
flowchart LR
    subgraph Basic
        A[1. Core Concepts] --> B[2. Getting Started] --> C[3. AI Agents & MCP] --> D[4. Links] --> E[5. Tips]
    end
    subgraph Medium
        F[6. Annotations] --> G[7. Search by Meaning] --> H[8. Views & Databases] --> I[9. Git Sync]
    end
    subgraph Advanced
        J[10. SPARQL]
    end
    E --> F
    I --> J
```

> **Short on time?** Read 1 and 2, start chatting with the agent, and keep [the cheat sheet](cerbo:///14b834c3-edc6-43b0-b9c5-7870820d4167) open.

Back to the vault [Index](cerbo:///6361b1e9-33c8-45e4-bdc6-7b396ce8f8c8).
