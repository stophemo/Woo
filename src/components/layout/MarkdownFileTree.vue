<template>
  <ul class="md-file-tree" :class="{ 'is-root': depth === 0 }">
    <li v-for="node in nodes" :key="node.path">
      <button
        v-if="node.kind === 'folder'"
        type="button"
        class="md-tree-row md-tree-folder"
        :style="{ paddingLeft: `${depth * 14 + 12}px` }"
        @click="$emit('toggle', node.path)"
      >
        <span class="md-tree-chevron" :class="{ open: expanded.has(node.path) }">›</span>
        <span class="md-tree-name">{{ node.name }}</span>
      </button>
      <button
        v-else
        type="button"
        class="md-tree-row md-tree-file"
        :class="{ active: activePath === node.path }"
        :style="{ paddingLeft: `${depth * 14 + 30}px` }"
        :title="node.path"
        @click="$emit('select', node.path)"
      >
        <span class="md-tree-file-dot"></span>
        <span class="md-tree-name">{{ node.name }}</span>
      </button>

      <MarkdownFileTree
        v-if="node.kind === 'folder' && node.children && expanded.has(node.path)"
        :nodes="node.children"
        :active-path="activePath"
        :expanded="expanded"
        :depth="depth + 1"
        @select="$emit('select', $event)"
        @toggle="$emit('toggle', $event)"
      />
    </li>
  </ul>
</template>

<script setup lang="ts">
import type { MarkdownTreeNode } from '../../types/markdownVault'

defineOptions({ name: 'MarkdownFileTree' })

withDefaults(
  defineProps<{
    nodes: MarkdownTreeNode[]
    activePath: string
    expanded: Set<string>
    depth?: number
  }>(),
  { depth: 0 },
)

defineEmits<{
  select: [path: string]
  toggle: [path: string]
}>()
</script>

<style scoped>
.md-file-tree {
  margin: 0;
  padding: 0;
  list-style: none;
}

.md-tree-row {
  display: flex;
  align-items: center;
  gap: 5px;
  width: 100%;
  min-height: 28px;
  padding-top: 3px;
  padding-right: 8px;
  padding-bottom: 3px;
  border: 0;
  border-radius: 5px;
  background: transparent;
  color: var(--text-secondary);
  cursor: pointer;
  font-size: 12px;
  text-align: left;
}

.md-tree-row:hover {
  background: var(--bg-hover);
  color: var(--text-primary);
}

.md-tree-file.active {
  background: var(--bg-selected);
  color: var(--text-on-selected);
  font-weight: 600;
}

.md-tree-chevron {
  display: inline-block;
  width: 12px;
  color: var(--text-muted);
  font-size: 15px;
  line-height: 1;
  transform: rotate(0deg);
  transition: transform 0.12s ease;
}

.md-tree-chevron.open {
  transform: rotate(90deg);
}

.md-tree-name {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.md-tree-file-dot {
  width: 5px;
  height: 5px;
  flex-shrink: 0;
  border-radius: 50%;
  background: var(--text-muted);
}

.md-tree-file.active .md-tree-file-dot {
  background: var(--accent);
}
</style>
