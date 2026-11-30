<script lang="ts">
  let {
    name
  }: {
    name:
      | 'undo'
      | 'redo'
      | 'light'
      | 'dark'
      | 'auto'
      | 'projects'
      | 'export'
      | 'printer'
      | 'back'
      | 'left-panel'
      | 'size-width'
      | 'size-height'
      | 'size-within'
      | 'size-bed';
  } = $props();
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
  {#if name === 'undo'}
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
  {:else if name === 'auto'}
    <rect x="2.5" y="3.5" width="15" height="10.5" rx="1" />
    <path d="M10 14v3m-3 0h6" />
  {:else if name === 'projects'}
    <path d="M2.5 15.5V5h5l2 2h8v8.5z" />
  {:else if name === 'export'}
    <path d="M10 2.5v10m-3.5-3.5 3.5 3.5L13.5 9M4 12v4.5h12V12" />
  {:else if name === 'printer'}
    <path d="M6 7V3h8v4M6 13H3V7h14v6h-3M6 10.5h8V17H6z" />
  {:else if name === 'back'}
    <path d="m8 4-6 6 6 6m-5-6h15" />
  {:else if name === 'size-width'}
    <path d="M2 4v12M18 4v12M3 10h14m-3-3 3 3-3 3M6 7l-3 3 3 3" />
  {:else if name === 'size-height'}
    <path d="M4 2h12M4 18h12M10 3v14m-3-3 3 3 3-3M7 6l3-3 3 3" />
  {:else if name === 'size-within'}
    <path d="M7 3H3v4m10-4h4v4m0 6v4h-4M3 13v4h4m0-10h6v6H7z" />
  {:else if name === 'size-bed'}
    <path d="M5.5 7h9l3 8h-15l3-8ZM2.5 15v2h15v-2M8 4h4m-2-2v4" />
  {:else}
    <rect x="2.5" y="4" width="15" height="12" rx="1" />
    <path d="M7 4v12" />
  {/if}
</svg>
