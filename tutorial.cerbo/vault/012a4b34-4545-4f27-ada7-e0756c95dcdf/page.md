# 4. Links and Backlinks

← [Cerbo Tutorial](cerbo:///0e360eba-5a4d-4b72-9367-054ba81520ad) · 📖 Concepts: [Link](cerbo:///91ec057e-4b8c-4603-8731-672d4e1648d7), [Backlinks](cerbo:///1ed27336-6f65-4cd1-b878-4d918f20e998), [UUID](cerbo:///9af37537-344e-44c7-a2a9-e1a53ade225c)

## Writing a link

A [link](cerbo:///91ec057e-4b8c-4603-8731-672d4e1648d7) points to the page [UUID](cerbo:///9af37537-344e-44c7-a2a9-e1a53ade225c):

```markdown
Back to the [Index](cerbo:///6361b1e9-33c8-45e4-bdc6-7b396ce8f8c8).
```

Live example: [Index](cerbo:///6361b1e9-33c8-45e4-bdc6-7b396ce8f8c8). The desktop editor of [Cerbo]{schema:SoftwareApplication} completes titles while you type a link, so you rarely copy UUIDs by hand. [Agents](cerbo:///1ed35740-a914-42a4-86c4-ad3beb1f242b) write links the same way, so a page named in a chat reply is clickable.

## Link forms

| Form | Meaning |
|------|---------|
| `cerbo:///<uuid>` | A page in **this** vault (what you write in pages). |
| `cerbo://<vault-id>/<uuid>` | The absolute name, used by the index, [SPARQL]{schema:ComputerLanguage} and agents. Saved into a page of the same vault, it is rewritten to the short form. |

> **In plain words:** the short form is like "room 137" inside your own house. The long form adds the address of the house.

## Broken links

A link to a UUID that doesn't exist, or whose page is in the [trash](cerbo:///ccf5b563-0b29-4989-8822-a20d87165457), is a **[broken link]{schema:DefinedTerm}**. Cerbo reports it and creates nothing for it.

## Backlinks

[Backlinks](cerbo:///1ed27336-6f65-4cd1-b878-4d918f20e998) are the pages that link *to* the page you are on. Cerbo does not store them in your files. It computes them from the [knowledge graph](cerbo:///7d63f6ae-dcbb-448c-8abe-ee96f987082a), so they are always current, even after a `git pull` in [Git]{schema:SoftwareApplication}.

In the desktop app they are in the **Links** tab of the right sidebar. Besides pages, the list shows every [view](cerbo:///8a4c72d4-f29f-4a01-b85b-a215ec34090a) that holds the page, with a view icon: a click shows that view in the sidebar and keeps the page open. Agents use the `page_backlinks` tool, and in the terminal you can run `cerbo page backlinks <uuid>`.

> Try it: open [Concepts](cerbo:///341a2c9f-a428-4546-8abf-5b0788092ba9) and look at its backlinks. Every concept page is listed there, because each one links back to it.