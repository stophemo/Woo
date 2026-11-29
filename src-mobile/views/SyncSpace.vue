<script setup lang="ts">
import { computed, onMounted, ref } from 'vue'
import { useRouter } from 'vue-router'
import { showToast } from 'vant'
import { cancel as cancelScan, checkPermissions, Format, requestPermissions, scan } from '@tauri-apps/plugin-barcode-scanner'
import webdavSpaceApi, { type WebdavSpaceConfigView } from '../../src/services/webdavSpaceApi'
import { invoke } from '../../src/services/api'
import {
  WEBDAV_PROVIDERS,
  findProvider,
  matchProvider,
} from '../../src/config/webdavProviders'

const router = useRouter()
const config = ref<WebdavSpaceConfigView | null>(null)
const providerId = ref('jianguoyun')
const endpoint = ref('https://dav.jianguoyun.com/dav')
const username = ref('')
const password = ref('')
const busy = ref(false)
const scanning = ref(false)
const notice = ref('')
const error = ref('')
const showProviderSheet = ref(false)

const currentProvider = computed(() => findProvider(providerId.value))
const providerActions = computed(() =>
  WEBDAV_PROVIDERS.map(provider => ({ name: provider.label, id: provider.id })),
)

function applyProvider() {
  if (currentProvider.value.endpoint) endpoint.value = currentProvider.value.endpoint
  else endpoint.value = ''
}

function onProviderSelect(action: { id: string }) {
  providerId.value = action.id
  applyProvider()
  showProviderSheet.value = false
}

async function loadConfig() {
  config.value = await webdavSpaceApi.getConfig()
  if (config.value.account.endpoint) {
    endpoint.value = config.value.account.endpoint
    username.value = config.value.account.username
    providerId.value = matchProvider(config.value.account.endpoint).id
  } else if (!endpoint.value) {
    endpoint.value = currentProvider.value.endpoint || 'https://dav.jianguoyun.com/dav'
  }
}

async function saveAccount() {
  if (busy.value) return
  busy.value = true
  notice.value = ''
  error.value = ''
  try {
    await webdavSpaceApi.connectAccount(endpoint.value, username.value, password.value || undefined)
    password.value = ''
    await loadConfig()
    notice.value = 'WebDAV 已保存。'
  } catch (err: any) {
    error.value = err?.message || '保存 WebDAV 失败'
  } finally {
    busy.value = false
  }
}

function setScanMode(active: boolean) {
  document.documentElement.classList.toggle('woo-scanning', active)
  document.body.classList.toggle('woo-scanning', active)
}

async function scanDevice() {
  if (scanning.value) return
  scanning.value = true
  notice.value = ''
  error.value = ''
  setScanMode(true)
  try {
    let permission = await checkPermissions()
    if (permission !== 'granted') permission = await requestPermissions()
    if (permission !== 'granted') throw new Error('需要相机权限才能扫码')
    const result = await scan({ windowed: true, formats: [Format.QRCode] })
    if (!result?.content) throw new Error('没有识别到二维码')
    await invoke('markdownVaultPairingImport', { payload: result.content })
    await loadConfig()
    notice.value = '已加入，可以开始同步。'
    showToast('已加入')
  } catch (err: any) {
    error.value = err?.message || '扫码失败'
  } finally {
    setScanMode(false)
    scanning.value = false
  }
}

async function cancelScanner() {
  try {
    await cancelScan()
  } catch {
    // 相机可能已经退出。
  }
}

onMounted(async () => {
  try {
    await loadConfig()
  } catch (err: any) {
    error.value = err?.message || '读取同步配置失败'
  }
})
</script>

<template>
  <div class="sync-page">
    <div v-show="!scanning" class="sync-content">
    <van-nav-bar title="同步" left-arrow fixed placeholder @click-left="router.back()" />

    <p class="hint">
      在 Mac 上填好 WebDAV，点「添加设备」生成二维码；这里扫码即可加入。
      不需要填子目录，Woo 会自己创建云端目录。
    </p>

    <van-cell-group inset title="WebDAV">
      <van-cell title="服务商" :value="currentProvider.label" is-link @click="showProviderSheet = true" />
      <van-field
        v-model="endpoint"
        label="服务器地址"
        :placeholder="currentProvider.endpointPlaceholder"
        clearable
      />
      <van-field v-model="username" label="账户" placeholder="WebDAV 账户" clearable />
      <van-field
        v-model="password"
        label="应用密码"
        type="password"
        :placeholder="config?.account.hasPassword ? '已保存，留空不改' : 'WebDAV 应用密码'"
        clearable
      />
      <van-cell :title="busy ? '正在连接…' : '保存'" is-link @click="saveAccount" />
      <div class="hint-block">{{ currentProvider.passwordHint }}</div>
    </van-cell-group>

    <van-cell-group inset title="添加设备">
      <van-cell
        title="扫码添加设备"
        label="扫描 Mac 上「添加设备」生成的二维码，会自动带入 WebDAV 账号"
        is-link
        :value="scanning ? '扫描中…' : ''"
        @click="scanDevice"
      />
      <van-cell
        v-if="config.identity.configured"
        title="本机已加入"
        :label="config.identity.deviceName"
        value="已连接"
      />
    </van-cell-group>

    <p v-if="config?.legacyNotice" class="hint">{{ config.legacyNotice }}</p>
    <p v-if="config?.notice" class="hint">{{ config.notice }}</p>
    <p v-if="notice" class="hint">{{ notice }}</p>
    <p v-if="error" class="hint error">{{ error }}</p>

    <van-action-sheet
      v-model:show="showProviderSheet"
      :actions="providerActions"
      cancel-text="取消"
      @select="onProviderSelect"
    />
    </div>

    <div v-if="scanning" class="scan-overlay">
      <div class="scan-frame"></div>
      <p class="scan-text">把 Mac 屏幕上的二维码放进框内</p>
      <button class="scan-cancel" @click="cancelScanner">取消</button>
    </div>
  </div>
</template>

<style>
html.woo-scanning, body.woo-scanning, html.woo-scanning #app,
html.woo-scanning #app > *, html.woo-scanning .sync-page,
html.woo-scanning .sync-content {
  background: transparent !important;
}
</style>

<style scoped>
.sync-page { padding: 12px 0 32px; display: flex; flex-direction: column; gap: 12px; }
.sync-content { display: flex; flex-direction: column; gap: 12px; padding-bottom: 32px; }
.scan-overlay { position: fixed; inset: 0; z-index: 9999; display: flex; flex-direction: column; align-items: center; justify-content: center; gap: 22px; background: transparent; }
.scan-frame { width: 68vw; height: 68vw; max-width: 280px; max-height: 280px; border: 3px solid rgba(255,255,255,.9); border-radius: 18px; box-shadow: 0 0 0 100vmax rgba(0,0,0,.35); }
.scan-text { color: #fff; font-size: 14px; text-shadow: 0 1px 3px rgba(0,0,0,.6); }
.scan-cancel { padding: 8px 22px; border: 1px solid rgba(255,255,255,.7); border-radius: 20px; background: rgba(0,0,0,.35); color: #fff; font-size: 14px; }
.hint { margin: 0 16px; color: var(--van-text-color-2); font-size: 12px; line-height: 1.6; }
.hint.error { color: var(--van-danger-color, #c0392b); }
.hint-block { padding: 8px 16px 12px; color: var(--van-text-color-2); font-size: 11px; line-height: 1.6; }
</style>
