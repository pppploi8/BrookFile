<template>
  <el-tree-select
    v-model="selectedPath"
    :data="treeData"
    :props="treeProps"
    :load="loadNodes"
    :cache-data="cacheData"
    lazy
    check-strictly
    :render-after-expand="false"
    fit-input-width
    :placeholder="placeholder"
    :disabled="disabled"
    :popper-style="{ maxWidth: 'calc(100vw - 24px)' }"
    clearable
    style="width: 100%"
  />
</template>

<script setup lang="ts">
import { computed, ref, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import { browseFiles, type FileItem } from '@/api/system'

interface TreeNode {
  value: string
  label: string
  children?: TreeNode[]
  isLeaf?: boolean
}

const { t } = useI18n()

const props = defineProps<{
  modelValue: string
  placeholder?: string
  disabled?: boolean
}>()

const emit = defineEmits<{
  (e: 'update:modelValue', value: string): void
}>()

const selectedPath = ref(props.modelValue || '')
const treeData = ref<TreeNode[]>([])
const cacheData = computed<TreeNode[]>(() => props.modelValue
  ? [{ value: props.modelValue, label: props.modelValue, isLeaf: true }]
  : [])
const treeProps = {
  label: 'label',
  children: 'children',
  isLeaf: (data: TreeNode) => data.isLeaf === true,
}

watch(() => props.modelValue, (newVal) => {
  selectedPath.value = newVal || ''
})

watch(selectedPath, (newVal) => {
  emit('update:modelValue', newVal || '')
})

const loadNodes = async (node: { level: number; data?: TreeNode }, resolve: (data: TreeNode[]) => void) => {
  if (node.level === 0) {
    resolve([
      {
        value: '/',
        label: t('init.rootDirectory'),
        isLeaf: false,
      },
    ])
    return
  }
  
  const path = node.data?.value === '/' ? '' : (node.data?.value || '')
  
  try {
    const response = await browseFiles(path)
    const folders = response.files
      .filter((file: FileItem) => file.file_type === 'directory')
      .sort((a: FileItem, b: FileItem) => a.name.localeCompare(b.name))
      .map((file: FileItem) => ({
        value: path ? `${path}/${file.name}` : file.name,
        label: file.name,
        isLeaf: false,
      }))
    
    resolve(folders)
  } catch {
    resolve([])
  }
}

defineExpose({
  refresh: () => {
    treeData.value = []
  }
})
</script>
