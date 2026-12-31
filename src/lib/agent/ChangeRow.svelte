<script lang="ts">
  /**
   * An object the agent changed, as a step among its tool calls (change
   * `changes-in-tool-group`). With the turn's texts a tap opens what the agent
   * changed as a diff (spec `object-types`), else the object itself.
   */
  import { ArrowUpRight, FilePen } from 'lucide-svelte';
  import { openCerboObject, openDiff } from '../stores.svelte';
  import type { ChangeItem, TitleOf } from './feed';
  import StepRow from './StepRow.svelte';

  let { item, titleOf }: { item: ChangeItem; titleOf?: TitleOf } = $props();

  function openChange() {
    if (item.files !== undefined) openDiff(item.path, item.files, 'Changes by the agent');
    else openCerboObject(item.path);
  }
</script>

<StepRow
  data-testid="agent-page-link"
  data-page={item.path}
  data-diff={item.files !== undefined}
  part="agent-change"
  Icon={FilePen}
  label="Changed"
  preview={titleOf?.(item.path) ?? item.path}
  link
  onToggle={openChange}
>
  {#snippet state()}<ArrowUpRight size={12} aria-hidden="true" />{/snippet}
</StepRow>
