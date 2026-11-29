<template>
  <div class="left-sidebar-wrapper" :class="{ 'is-mobile': isMobile }">
    <aside class="left-sidebar" :class="{ 'collapsed': !isOpen }" @contextmenu="handleContextMenu">
        <div class="sidebar-section" @contextmenu.stop.prevent>
            <div class="sidebar-item sidebar-primary-action" @click="handleNewDocument">
                <IconNewDocument />
                <span>新建文档</span>
            </div>
            <div class="sidebar-item" :class="{ selected: store.selectedFolderId === SEARCH_FOLDER_ID }" v-if="!isSearchMode" @click="enableSearch">
                <IconSearch />
                <span>搜索</span>
            </div>
            <div class="sidebar-item search-item" v-else>
                <IconSearch />
                <input 
                    ref="searchInputRef"
                    v-model="searchKeyword" 
                    type="text" 
                    class="search-input-inline"
                    placeholder="搜索标题和内容..."
                    @input="handleSearchInput"
                    @blur="handleSearchBlur"
                    @keyup.escape="disableSearch"
                />
            </div>
            <div class="sidebar-item" :class="{ selected: store.selectedFolderId === ALL_FOLDER_ID }" @click="handleOpenAll">
                <IconFile />
                <span>全部</span>
            </div>
            <div class="sidebar-item" :class="{ selected: vaultMode }" @click="$emit('open-vault')">
                <IconFile />
                <span>Markdown 文件库</span>
            </div>
            <div class="sidebar-item" :class="{ selected: store.selectedFolderId === DRAFT_FOLDER_ID }" @click="handleOpenDraftBox">
                <IconDraft />
                <span>草稿箱</span>
            </div>
            <div class="sidebar-item" :class="{ selected: store.selectedFolderId === TRASH_FOLDER_ID }" @click="handleOpenTrashBox">
                <IconTrash />
                <span>废纸篓</span>
            </div>
        </div>
        <div class="divider"></div>
        <div class="folder-section-header" @contextmenu.stop.prevent>
            <button type="button" title="新建文件夹" aria-label="新建文件夹" @click.stop="handleCreateRootFolder">
                <IconNewDocument />
            </button>
        </div>
        <div class="sidebar-section folder-tree-section">
            <FolderTree 
                :folders="store.folders" 
                :selected-folder-id="store.selectedFolderId"
                @context-menu="handleFolderContextMenu"
                @folder-select="handleFolderSelect"
                @rename="handleRename"
            />
        </div>

        <!-- 右键菜单 -->
        <ContextMenu
            v-if="showContextMenu"
            :position="contextMenuPosition"
            :items="contextMenuItems"
            @select="handleMenuSelect"
            @close="closeContextMenu"
        />

        <!-- 加锁密码弹窗 -->
        <LockPasswordDialog
            v-if="showLockDialog"
            :mode="lockDialogMode"
            @confirm="handleLockConfirm"
            @cancel="handleLockCancel"
        />
    </aside>

    <!-- 移动端遮罩层 -->
    <div
      v-if="isMobile && isOpen"
      class="left-sidebar-overlay"
      @click="$emit('close')"
    ></div>
  </div>
</template>

<script setup lang="ts">
import { ref, nextTick, watch } from 'vue'
import FolderTree from './FolderTree.vue'
import ContextMenu from '../ui/ContextMenu.vue'
import IconNewDocument from '../icons/IconNewDocument.vue'
import IconSearch from '../icons/IconSearch.vue'
import IconFile from '../icons/IconFile.vue'
import IconDraft from '../icons/IconDraft.vue'
import IconTrash from '../icons/IconTrash.vue'
import { useWorkspaceStore } from '../../stores/workspace'
import { log } from '../../services/logger'
import { useLockStore } from '../../stores/lock'
import LockPasswordDialog from './LockPasswordDialog.vue'
import type { FolderNode, ContextMenuPosition, ContextMenuItem } from '../../types/folder'

interface Props {
    isOpen: boolean
    isMobile?: boolean
    vaultMode?: boolean
}

const props = defineProps<Props>()

const emit = defineEmits<{
  close: []
  'open-vault': []
}>()

const store = useWorkspaceStore()
const lockStore = useLockStore()
const SEARCH_FOLDER_ID = '__search__'
const ALL_FOLDER_ID = '__all__'
const DRAFT_FOLDER_ID = '__drafts__'
const TRASH_FOLDER_ID = '__trash__'

// 加锁弹窗状态
const showLockDialog = ref(false)
const lockDialogMode = ref<'set' | 'verify'>('verify')
const pendingLockTarget = ref<FolderNode | null>(null)

// 搜索相关状态
const isSearchMode = ref(false)
const searchKeyword = ref('')
const searchInputRef = ref<HTMLInputElement | null>(null)
let searchDebounceTimer: number | null = null

// 启用搜索模式
const enableSearch = async () => {
    isSearchMode.value = true
    searchKeyword.value = ''
    // 取消文件夹选中，进入全局搜索模式
    store.selectedFolderId = null
    store.selectedDocumentId = null
    // 清空当前文档
    if (store.currentDocument) {
        // 通过重置选中文档ID来清空currentDocument
        store.selectedDocumentId = null
    }
    
    await nextTick()
    searchInputRef.value?.focus()
}

// 禁用搜索模式
const disableSearch = () => {
    isSearchMode.value = false
    searchKeyword.value = ''
    if (searchDebounceTimer) {
        clearTimeout(searchDebounceTimer)
        searchDebounceTimer = null
    }
    // 清空搜索结果（通过调用openSearch传入空字符串）
    store.openSearch('')
}

// 搜索输入失焦处理：输入栏失焦即关闭搜索模式
const handleSearchBlur = () => {
    if (!searchKeyword.value.trim()) {
        // 输入框为空时，直接退出搜索模式，不触发搜索
        isSearchMode.value = false
        return
    }
    // 延时关闭，避免点击输入栏内其他元素时误触
    setTimeout(() => {
        if (isSearchMode.value) {
            disableSearch()
        }
    }, 200)
}

// 处理搜索输入（带防抖）
const handleSearchInput = () => {
    if (searchDebounceTimer) {
        clearTimeout(searchDebounceTimer)
    }
    
    searchDebounceTimer = window.setTimeout(async () => {
        const keyword = searchKeyword.value.trim()
        if (!keyword) {
            // 空关键词，清空结果
            await store.openSearch('')
            return
        }
        
        log.app.info('[LeftSidebar] searching with:', keyword)
        await store.openSearch(keyword)
        log.app.info('[LeftSidebar] search completed')
    }, 300) // 300ms 防抖
}

// 监听搜索模式关闭，清理定时器
watch(isSearchMode, (newVal) => {
    if (!newVal && searchDebounceTimer) {
        clearTimeout(searchDebounceTimer)
        searchDebounceTimer = null
    }
})

// 右键菜单状态
const showContextMenu = ref(false)
const contextMenuPosition = ref<ContextMenuPosition>({ x: 0, y: 0 })
const contextMenuItems = ref<ContextMenuItem[]>([])
const selectedFolder = ref<FolderNode | null>(null)
const contextMenuTarget = ref<'folder' | 'empty'>('empty')

// 处理目录选中（点击目录时触发）
const handleFolderSelect = (folder: FolderNode) => {
    store.selectFolder(folder.id)
    store.toggleFolder(folder)
    if (props.isMobile) {
        emit('close')
    }
}

// 处理空白区域右键点击
const handleContextMenu = (event: MouseEvent) => {
    event.preventDefault()
    event.stopPropagation()
    
    contextMenuTarget.value = 'empty'
    selectedFolder.value = null
    
    contextMenuPosition.value = { x: event.clientX, y: event.clientY }
    contextMenuItems.value = [
        { label: '新建文件夹', action: 'createRoot' }
    ]
    showContextMenu.value = true
}

// 处理文件夹右键点击（由子组件触发）
const handleFolderContextMenu = (data: { folder: FolderNode, position: ContextMenuPosition }) => {
    contextMenuTarget.value = 'folder'
    selectedFolder.value = data.folder

    contextMenuPosition.value = data.position
    contextMenuItems.value = data.folder.isLocked
      ? [{ label: '解锁', action: 'toggleLock' }]
      : [
          { label: '创建同级目录', action: 'createSibling' },
          { label: '创建子目录', action: 'createChild' },
          { label: '重命名', action: 'rename' },
          { label: '加锁', action: 'toggleLock' },
          { label: '删除当前目录', action: 'delete', disabled: false }
        ]
    showContextMenu.value = true
}

// 处理菜单项选择
const handleMenuSelect = (action: string) => {
  log.app.info('[LeftSidebar] 菜单选择:', action, '选中的目录:', selectedFolder.value)
  switch (action) {
    case 'createRoot':
      log.app.info('[LeftSidebar] 调用 createRootFolder')
      store.createRootFolder().then(() => {
        log.app.info('[LeftSidebar] createRootFolder 完成, 当前文件夹数:', store.folders.length)
      }).catch((e: any) => {
        log.app.error('[LeftSidebar] createRootFolder 失败:', e)
      })
      break
    case 'createSibling':
      if (selectedFolder.value) store.createSiblingFolder(selectedFolder.value)
      break
    case 'createChild':
      if (selectedFolder.value) store.createChildFolder(selectedFolder.value)
      break
    case 'rename':
      if (selectedFolder.value) store.editingFolderId = selectedFolder.value.id
      break
    case 'delete':
      if (selectedFolder.value) store.deleteFolder(selectedFolder.value)
      break
    case 'toggleLock':
      if (selectedFolder.value) {
        handleLockAction(selectedFolder.value)
      }
      break
  }
  closeContextMenu()
}

// ============ 加锁/解锁 ============
function handleLockAction(folder: FolderNode) {
  // 解锁操作始终需要验证密码
  if (folder.isLocked) {
    lockDialogMode.value = 'verify'
    pendingLockTarget.value = folder
    showLockDialog.value = true
    return
  }
  // 已设置密码时，加锁本身不需要再次验证；下一次解锁仍会要求输入密码。
  if (lockStore.hasPassword) {
    performToggleLock(folder)
    return
  }
  lockDialogMode.value = 'set'
  pendingLockTarget.value = folder
  showLockDialog.value = true
}

async function handleLockConfirm(_password: string) {
  showLockDialog.value = false
  const target = pendingLockTarget.value
  pendingLockTarget.value = null
  if (target) {
    await performToggleLock(target)
  }
}

function handleLockCancel() {
  showLockDialog.value = false
  pendingLockTarget.value = null
}

async function performToggleLock(folder: FolderNode) {
  try {
    if (folder.isLocked) {
      await lockStore.unlockFolder(folder.id)
    } else {
      await lockStore.lockFolder(folder.id)
    }
    await store.syncRefresh()
  } catch (e: any) {
    store.error = e?.message || '操作失败'
  }
}

// 关闭右键菜单
const closeContextMenu = () => {
    showContextMenu.value = false
    selectedFolder.value = null
}

// 处理重命名
const handleRename = (data: { folder: FolderNode, newName: string }) => {
    store.renameFolder(data.folder, data.newName)
}

// 新建文档：有选中真实目录则在该目录下创建，否则归入草稿箱
const handleNewDocument = () => {
    store.createNewDocument()
    if (props.isMobile) {
        emit('close')
    }
}

const handleCreateRootFolder = () => {
    void store.createRootFolder()
}

// 打开全部文稿视图
const handleOpenAll = () => {
    void store.openAllDocuments()
    if (props.isMobile) {
        emit('close')
    }
}

// 打开草稿箱视图
const handleOpenDraftBox = () => {
    store.openDraftBox()
    if (props.isMobile) {
        emit('close')
    }
}

const handleOpenTrashBox = () => {
    void store.openTrashBox()
    if (props.isMobile) {
        emit('close')
    }
}
</script>

<style scoped>
.left-sidebar-wrapper {
  display: flex;
  flex-shrink: 0;
}

.left-sidebar-wrapper.is-mobile {
  position: fixed;
  top: var(--top-menu-height);
  left: 0;
  bottom: 0;
  z-index: 200;
  pointer-events: none;
}

.left-sidebar-wrapper.is-mobile .left-sidebar {
  position: absolute;
  top: 0;
  left: 0;
  bottom: 0;
  width: 280px;
  transform: translateX(0);
  pointer-events: auto;
  box-shadow: var(--shadow-dropdown);
}

.left-sidebar-wrapper.is-mobile .left-sidebar.collapsed {
  transform: translateX(-100%);
  width: 280px;
  opacity: 1;
}

.left-sidebar-overlay {
  position: fixed;
  top: var(--top-menu-height);
  left: 0;
  right: 0;
  bottom: 0;
  background-color: rgba(0, 0, 0, 0.35);
  z-index: -1;
  pointer-events: auto;
}

.left-sidebar {
    width: 224px;
    background-color: var(--bg-secondary);
    border-right: 1px solid var(--border-primary);
    padding: 16px 12px 12px;
    overflow-y: auto;
    overflow-x: hidden;
    transition: width 0.3s, padding 0.3s, opacity 0.3s, transform 0.3s ease, var(--theme-transition);
    display: flex;
    flex-direction: column;
    user-select: none;
}

.left-sidebar.collapsed {
    width: 0;
    padding: 0;
    opacity: 0;
    overflow: hidden;
}

.sidebar-section {
    margin-top: 4px;
    margin-bottom: 4px;
}

.folder-tree-section {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
}

.sidebar-bottom {
    flex-shrink: 0;
    margin-top: auto;
}

.sidebar-item {
    padding: 0 10px;
    margin: 2px 0;
    cursor: pointer;
    border-radius: 6px;
    font-size: 13px;
    color: var(--text-secondary);
    display: flex;
    align-items: center;
    gap: 10px;
    transition: all 0.2s;
    height: 38px;
}

.sidebar-item:hover {
    background-color: var(--bg-hover);
}

.sidebar-item:active {
    background-color: var(--bg-active);
}

.sidebar-item.selected {
    background-color: var(--bg-selected);
    color: var(--text-on-selected);
    font-weight: 600;
}

.sidebar-primary-action {
    margin-bottom: 6px;
    background-color: var(--accent-light);
    color: var(--text-on-selected);
    font-weight: 600;
}

.sidebar-primary-action:hover {
    background-color: var(--bg-selected-hover);
}

.sidebar-item :deep(svg) {
    width: 16px;
    height: 16px;
    color: currentColor;
    stroke-width: 1.7;
    flex-shrink: 0;
}

.sidebar-item span {
    flex: 1;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
}

/* 搜索模式下的输入框样式 */
.sidebar-item.search-item {
    padding: 6px 8px;
    gap: 8px;
    cursor: default;
}

.sidebar-item.search-item:hover {
    background-color: var(--bg-secondary);
}

.search-input-inline {
    flex: 1;
    border: none;
    background: transparent;
    color: var(--text-primary);
    font-size: 13px;
    outline: none;
    padding: 0;
    margin: 0;
}

.search-input-inline::placeholder {
    color: var(--text-secondary);
}

.search-input-inline:focus {
    background-color: var(--bg-elevated);
    border-radius: 4px;
    padding: 2px 6px;
    margin: -2px -6px;
}

.search-item:focus-within {
    background-color: var(--bg-hover);
    border-radius: 6px;
}

.divider {
    display: none;
}

.folder-section-header {
    display: flex;
    align-items: center;
    justify-content: flex-end;
    height: 24px;
    margin: 10px 8px 4px;
    color: var(--text-muted);
    font-size: 11px;
}

.folder-section-header button {
    display: grid;
    width: 26px;
    height: 26px;
    padding: 0;
    place-items: center;
    border: 0;
    border-radius: 5px;
    background: transparent;
    color: var(--text-muted);
    cursor: pointer;
}

.folder-section-header button:hover {
    background-color: var(--bg-hover);
    color: var(--accent);
}

.folder-section-header button :deep(svg) {
    width: 15px;
    height: 15px;
    stroke-width: 1.7;
}

</style>
