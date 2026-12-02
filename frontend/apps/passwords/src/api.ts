const BF = (window as any).bf || {}

type Any = any

export interface ApiResponse {
  success: boolean
  fail_code?: string | null
}

function failure(error: Any): ApiResponse {
  return { success: false, fail_code: (error && error.fail_code) || 'INTERNAL_ERROR' }
}

async function invoke(method: string, payload?: Any): Promise<Any> {
  try {
    return await BF.call(method, payload === undefined ? {} : payload)
  } catch (error) {
    return failure(error)
  }
}

export interface VaultListItem {
  id: string
  name: string
  description: string
  path: string
  filename: string
  created_at: string | null
  updated_at: string | null
}

export interface VaultListResponse {
  vaults: VaultListItem[]
}

export interface CreateVaultRequest {
  name: string
  description?: string
  path: string
  filename: string
  file_data: string
}

export interface CreateVaultResponse {
  success: boolean
  fail_code?: string
  id?: string
}

export interface UpdateVaultRequest {
  id: string
  file_data?: string
}

export interface UpdateVaultMetaRequest {
  id: string
  name?: string
  description?: string
}

export interface ImportVaultRequest {
  name: string
  description?: string
  file_path: string
}

export interface ImportVaultResponse {
  success: boolean
  fail_code?: string
  id?: string
}

export async function listVaults(): Promise<VaultListResponse> {
  const result = await invoke('vaultList')
  return {
    ...(result && typeof result === 'object' ? result : {}),
    vaults: result && Array.isArray(result.vaults) ? result.vaults : [],
  }
}

export async function createVault(data: CreateVaultRequest): Promise<CreateVaultResponse> {
  return invoke('vaultCreate', data)
}

export async function updateVault(data: UpdateVaultRequest): Promise<ApiResponse> {
  return invoke('vaultUpdate', { id: data.id, file_data: data.file_data })
}

export async function updateVaultMeta(data: UpdateVaultMetaRequest): Promise<ApiResponse> {
  return invoke('vaultUpdateMeta', data)
}

export async function deleteVault(id: string): Promise<ApiResponse> {
  return invoke('vaultDelete', { id })
}

export async function importVault(data: ImportVaultRequest): Promise<ImportVaultResponse> {
  return invoke('vaultImport', data)
}

export async function uploadSingleFile(filePath: string, fileData: string): Promise<ApiResponse & { path?: string }> {
  try {
    const binary = atob(fileData)
    const bytes = new Uint8Array(binary.length)
    for (let i = 0; i < binary.length; i++) bytes[i] = binary.charCodeAt(i)
    const blob = new Blob([bytes])
    const result = await BF.save('prepareWrite', blob, { path: filePath })
    return { success: true, path: (result && result.path) || filePath }
  } catch (error) {
    return failure(error)
  }
}

export async function fetchDownloadFile(path: string, signal?: AbortSignal): Promise<Response> {
  if (signal && signal.aborted) throw Object.assign(new Error('aborted'), { fail_code: 'ABORTED' })
  const blob: Blob = await BF.file('readFile', { path })
  if (signal && signal.aborted) throw Object.assign(new Error('aborted'), { fail_code: 'ABORTED' })
  return new Response(blob, {
    status: 200,
    headers: {
      'Content-Type': blob.type || 'application/octet-stream',
      'Content-Length': String(blob.size),
    },
  })
}
