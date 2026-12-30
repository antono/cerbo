# Trash

← [Concepts](cerbo:///341a2c9f-a428-4546-8abf-5b0788092ba9)

The **[trash]{schema:DefinedTerm}** holds deleted objects. Deleting a [Page](cerbo:///e3e19ec8-b687-48f4-8fba-3e258fd0e7c4) moves it there instead of erasing it.

> **In plain words:** like the recycle bin on your computer. Nothing you or an agent deletes is gone for good until the trash itself is emptied.

## Key facts

- Lives in the `trash/` folder of the vault.
- Applies to everyone, at every permission level: even an [Agent](cerbo:///1ed35740-a914-42a4-86c4-ad3beb1f242b) in `auto` mode can't destroy a page.
- A link to a page in the trash counts as broken until the page is restored.
- The **Trash** button in the toolbar opens it: **Restore** brings an object back, and **Empty trash** erases everything in it for good, after asking.
- Restore a page there, with `page_restore` (agents) or by asking the agent "restore the page I deleted".

## In the tutorial

- [1. Core Concepts](cerbo:///ef0baea4-b6b8-4511-bd35-d4d06666c2d2)
- [3. AI Agents and MCP](cerbo:///1b051d69-606b-42d6-b02b-fc3e117f8156)