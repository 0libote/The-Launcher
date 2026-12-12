<script lang="ts">
  import { Dialog } from 'bits-ui';
  import type { Snippet } from 'svelte';
  import { cn } from '../lib/utils';
  import Button from './ui/button.svelte';
  import Icon from './Icon.svelte';

  let {
    title,
    close,
    children,
    wide = false,
    page = false,
    error = '',
    focusFirstField = false,
  }: {
    title: string;
    close: () => void;
    children: Snippet;
    wide?: boolean;
    page?: boolean;
    error?: string;
    focusFirstField?: boolean;
  } = $props();
  let content: HTMLDivElement;
  let alert = $state<HTMLParagraphElement>();
  $effect(() => {
    if (error) alert?.scrollIntoView({ block: 'nearest' });
  });
  function focusField(event: Event) {
    if (!focusFirstField) return;
    const field = content?.querySelector<HTMLElement>(
      'input, select, textarea',
    );
    if (field) {
      event.preventDefault();
      field.focus();
    }
  }
</script>

<Dialog.Root
  open
  onOpenChange={(open) => {
    if (!open) close();
  }}
>
  <Dialog.Portal>
    <Dialog.Overlay class="dialog-overlay" />
    <Dialog.Content
      onOpenAutoFocus={focusField}
      class={cn('dialog-panel', wide && 'wide', page && 'page')}
    >
      <div class="modal-heading">
        <Dialog.Title class="modal-title">{title}</Dialog.Title>
        <Button variant="icon" onclick={close} aria-label="Close dialog"
          ><Icon name="close" /></Button
        >
      </div>
      <div bind:this={content} class="modal-content">
        {@render children()}
        {#if error}<p bind:this={alert} class="inline-error" role="alert">
            {error}
          </p>{/if}
      </div>
    </Dialog.Content>
  </Dialog.Portal>
</Dialog.Root>
