<script lang="ts">
  let { name }: { name: 'view' | 'undo' | 'redo' | 'light' | 'dark' | 'auto' } = $props();
</script>

<svg
  width="19"
  height="19"
  viewBox="0 0 20 20"
  fill="none"
  stroke="currentColor"
  stroke-width="1.4"
  stroke-linecap="round"
  stroke-linejoin="round"
  aria-hidden="true"
>
  {#if name === 'view'}
    <path d="M2 10s2.9-5 8-5 8 5 8 5-2.9 5-8 5-8-5-8-5Z" />
    <circle cx="10" cy="10" r="2.1" />
  {:else if name === 'undo'}
    <path d="m7 3-4 4 4 4M3.5 7H12a4.5 4.5 0 0 1 0 9H9" />
  {:else if name === 'redo'}
    <path d="m13 3 4 4-4 4m3.5-4H8a4.5 4.5 0 0 0 0 9h3" />
  {:else if name === 'light'}
    <circle cx="10" cy="10" r="3.5" />
    <path
      d="M10 2v2m0 12v2M2 10h2m12 0h2M4.3 4.3l1.4 1.4m8.6 8.6 1.4 1.4m0-11.4-1.4 1.4m-8.6 8.6-1.4 1.4"
    />
  {:else if name === 'dark'}
    <path d="M16.9 12.3A7.1 7.1 0 0 1 7.7 3.1a7.1 7.1 0 1 0 9.2 9.2Z" />
  {:else}
    <rect x="2.5" y="3.5" width="15" height="10.5" rx="1" />
    <path d="M10 14v3m-3 0h6" />
  {/if}
</svg>
