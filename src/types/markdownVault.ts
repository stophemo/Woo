export interface MarkdownNoteSummary {
  path: string
  sizeBytes: number
  contentHash: string
  blockCount: number
  updatedAt: string
}

export interface MarkdownTreeNode {
  name: string
  path: string
  kind: 'folder' | 'file'
  children?: MarkdownTreeNode[]
}
