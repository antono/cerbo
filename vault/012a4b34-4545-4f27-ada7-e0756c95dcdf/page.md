# 4. Links and Backlinks

← [Cerbo Tutorial](cerbo:///0e360eba-5a4d-4b72-9367-054ba81520ad)

## Writing a link

A link points to the page UUID:

```markdown
Back to the [Index](cerbo:///6361b1e9-33c8-45e4-bdc6-7b396ce8f8c8).
```

Live example: [Index](cerbo:///6361b1e9-33c8-45e4-bdc6-7b396ce8f8c8). The desktop editor completes titles while you type a link, so you rarely copy UUIDs by hand. Agents write links the same way, so a page named in a chat reply is clickable.

## Link forms

| Form | Meaning |
|------|---------|
| `cerbo:///<uuid>` | A page in **this** vault (what you write in pages). |
| `cerbo://<vault-id>/<uuid>` | The absolute name, used by the index, SPARQL and agents. Saved into a page of the same vault, it is rewritten to the short form. |

> **In plain words:** the short form is like "room 137" inside your own house. The long form adds the address of the house.

## Broken links

A link to a UUID that doesn't exist, or whose page is in the trash, is a **broken link**. Cerbo reports it and creates nothing for it.

## Backlinks

Backlinks are the pages that link *to* the page you are on. Cerbo does not store them in your files. It computes them from the index, so they are always current, even after a `git pull`.

In the desktop app they are in the right sidebar. Agents use the `backlinks` tool, and in the terminal you can run `cerbo page backlinks <uuid>`.
