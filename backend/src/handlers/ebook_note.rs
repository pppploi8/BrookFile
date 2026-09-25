//! 阅读笔记接口（电子书模块）。
//!
//! 存储布局与命名规则见 `crate::ebook::reading_notes`；编辑内容走 `/ws/note` 的实时同步，
//! 所以这里没有 save 接口——list / read / create / rename / delete 只负责文件生命周期，
//! 另加截图资产的 upload 与读取。

use actix_multipart::Multipart;
use actix_web::{web, HttpRequest, HttpResponse, Responder};
use futures_util::StreamExt;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::HashSet;
use std::path::{Path, PathBuf};

use crate::app_state::AppState;
use crate::ebook::reading_notes::{
    asset_content_type, asset_relative_path, book_assets_dir, book_notes_dir, detect_image_ext,
    extract_asset_refs, is_valid_asset_name, is_valid_note_name, list_note_files, note_file_name,
    note_relative_path, note_title, ASSET_STEM_LEN,
};
use crate::ebook::EbookDb;
use crate::handlers::{
    delete_file_with_recycle, get_current_user_id, get_ebook_path, get_recycle_bin_path,
    get_user_root_path, internal_error_response, is_safe_name, ApiResponse,
};

const NOTE_LIST_API: &str = "/api/ebook/note/list";
const NOTE_READ_API: &str = "/api/ebook/note/read";
const NOTE_CREATE_API: &str = "/api/ebook/note/create";
const NOTE_RENAME_API: &str = "/api/ebook/note/rename";
const NOTE_DELETE_API: &str = "/api/ebook/note/delete";
const ASSET_UPLOAD_API: &str = "/api/ebook/note/asset/upload";
const ASSET_GET_API: &str = "/api/ebook/note/asset";

fn fail(code: &str) -> HttpResponse {
    HttpResponse::Ok().json(ApiResponse {
        success: false,
        fail_code: Some(code.to_string()),
    })
}

/// 一次笔记请求的公共上下文：已确认用户、电子书目录与书籍存在
struct NoteCtx {
    ebook_path: String,
    book_id: String,
    notes_dir: PathBuf,
    assets_dir: PathBuf,
}

impl NoteCtx {
    fn note_path(&self, file_name: &str) -> PathBuf {
        self.notes_dir.join(file_name)
    }
}

/// 解析公共上下文。book_id 会拼进路径，因此先做文件名级校验，再确认书籍确实在书架上。
fn resolve_ctx(
    http_req: &HttpRequest,
    app_state: &web::Data<AppState>,
    book_id: &str,
    api: &str,
) -> Result<NoteCtx, HttpResponse> {
    let user_id = get_current_user_id(http_req, app_state)?;
    let root_path = get_user_root_path(http_req, app_state)?;
    let ebook_path = get_ebook_path(app_state, &user_id)?;

    if !is_safe_name(book_id) {
        return Err(fail("BOOK_NOT_FOUND"));
    }

    let db = EbookDb::open(Path::new(&root_path), &ebook_path)
        .map_err(|e| internal_error_response(api, &e))?;
    match db.get_book(book_id) {
        Ok(Some(_)) => {}
        Ok(None) => return Err(fail("BOOK_NOT_FOUND")),
        Err(e) => return Err(internal_error_response(api, &e)),
    }

    let notes_dir = book_notes_dir(Path::new(&root_path), &ebook_path, book_id);
    let assets_dir = book_assets_dir(Path::new(&root_path), &ebook_path, book_id);
    Ok(NoteCtx {
        ebook_path,
        book_id: book_id.to_string(),
        notes_dir,
        assets_dir,
    })
}

// ==================== 列表 ====================

#[derive(Deserialize)]
pub struct NoteListRequest {
    pub book_id: String,
}

#[derive(Serialize)]
pub struct NoteListItem {
    pub name: String,
    pub title: String,
    pub updated_at: u64,
    pub size: u64,
}

#[derive(Serialize)]
pub struct NoteListResponse {
    pub success: bool,
    pub notes: Vec<NoteListItem>,
}

pub async fn ebook_note_list(
    req: web::Json<NoteListRequest>,
    http_req: HttpRequest,
    app_state: web::Data<AppState>,
) -> impl Responder {
    let ctx = match resolve_ctx(&http_req, &app_state, &req.book_id, NOTE_LIST_API) {
        Ok(ctx) => ctx,
        Err(resp) => return resp,
    };

    let notes = list_note_files(&ctx.notes_dir)
        .into_iter()
        .map(|(name, updated_at)| {
            let size = ctx
                .note_path(&name)
                .metadata()
                .map(|m| m.len())
                .unwrap_or(0);
            NoteListItem {
                title: note_title(&name),
                name,
                updated_at,
                size,
            }
        })
        .collect();

    HttpResponse::Ok().json(NoteListResponse {
        success: true,
        notes,
    })
}

// ==================== 读取 ====================

#[derive(Deserialize)]
pub struct NoteReadRequest {
    pub book_id: String,
    pub name: String,
}

#[derive(Serialize)]
pub struct NoteReadResponse {
    pub success: bool,
    pub content: String,
}

pub async fn ebook_note_read(
    req: web::Json<NoteReadRequest>,
    http_req: HttpRequest,
    app_state: web::Data<AppState>,
) -> impl Responder {
    let ctx = match resolve_ctx(&http_req, &app_state, &req.book_id, NOTE_READ_API) {
        Ok(ctx) => ctx,
        Err(resp) => return resp,
    };

    if !is_valid_note_name(&req.name) {
        return fail("INVALID_NOTE_NAME");
    }
    let file_name = note_file_name(&req.name);
    let path = ctx.note_path(&file_name);
    if !path.is_file() {
        return fail("NOTE_NOT_FOUND");
    }

    match std::fs::read_to_string(&path) {
        Ok(content) => HttpResponse::Ok().json(NoteReadResponse {
            success: true,
            content,
        }),
        Err(e) => internal_error_response(NOTE_READ_API, &e.to_string()),
    }
}

// ==================== 新建 ====================

#[derive(Deserialize)]
pub struct NoteCreateRequest {
    pub book_id: String,
    pub name: String,
}

#[derive(Serialize)]
pub struct NoteNameResponse {
    pub success: bool,
    pub name: String,
}

pub async fn ebook_note_create(
    req: web::Json<NoteCreateRequest>,
    http_req: HttpRequest,
    app_state: web::Data<AppState>,
) -> impl Responder {
    let ctx = match resolve_ctx(&http_req, &app_state, &req.book_id, NOTE_CREATE_API) {
        Ok(ctx) => ctx,
        Err(resp) => return resp,
    };

    if !is_valid_note_name(&req.name) {
        return fail("INVALID_NOTE_NAME");
    }
    let file_name = note_file_name(&req.name);
    let path = ctx.note_path(&file_name);
    // 重名不静默加后缀：用户按这个名字找笔记，改了名他会找不到刚建的那篇
    if path.exists() {
        return fail("NOTE_ALREADY_EXISTS");
    }
    if let Err(e) = std::fs::create_dir_all(&ctx.notes_dir) {
        return internal_error_response(NOTE_CREATE_API, &e.to_string());
    }
    // ws 要求文件已存在才能开会话，故先落一个空文件
    if let Err(e) = std::fs::write(&path, "") {
        return internal_error_response(NOTE_CREATE_API, &e.to_string());
    }

    HttpResponse::Ok().json(NoteNameResponse {
        success: true,
        name: file_name,
    })
}

// ==================== 重命名 ====================

#[derive(Deserialize)]
pub struct NoteRenameRequest {
    pub book_id: String,
    pub name: String,
    pub new_name: String,
}

pub async fn ebook_note_rename(
    req: web::Json<NoteRenameRequest>,
    http_req: HttpRequest,
    app_state: web::Data<AppState>,
) -> impl Responder {
    let ctx = match resolve_ctx(&http_req, &app_state, &req.book_id, NOTE_RENAME_API) {
        Ok(ctx) => ctx,
        Err(resp) => return resp,
    };

    if !is_valid_note_name(&req.name) {
        return fail("INVALID_NOTE_NAME");
    }
    if !is_valid_note_name(&req.new_name) {
        return fail("INVALID_NOTE_NAME");
    }

    let old_name = note_file_name(&req.name);
    let new_name = note_file_name(&req.new_name);
    let old_path = ctx.note_path(&old_name);
    if !old_path.is_file() {
        return fail("NOTE_NOT_FOUND");
    }
    if new_name == old_name {
        return HttpResponse::Ok().json(NoteNameResponse {
            success: true,
            name: new_name,
        });
    }
    let new_path = ctx.note_path(&new_name);
    if new_path.exists() {
        return fail("NOTE_ALREADY_EXISTS");
    }

    if let Err(e) = std::fs::rename(&old_path, &new_path) {
        return internal_error_response(NOTE_RENAME_API, &e.to_string());
    }
    // 快照必须跟着改名，否则下次打开会读到旧内容（内容"复活"）
    let old_yjs = old_path.with_extension("yjs");
    if old_yjs.is_file() {
        let new_yjs = new_path.with_extension("yjs");
        if let Err(e) = std::fs::rename(&old_yjs, &new_yjs) {
            return internal_error_response(NOTE_RENAME_API, &e.to_string());
        }
    }

    HttpResponse::Ok().json(NoteNameResponse {
        success: true,
        name: new_name,
    })
}

// ==================== 删除 ====================

#[derive(Deserialize)]
pub struct NoteDeleteRequest {
    pub book_id: String,
    pub name: String,
}

pub async fn ebook_note_delete(
    req: web::Json<NoteDeleteRequest>,
    http_req: HttpRequest,
    app_state: web::Data<AppState>,
) -> impl Responder {
    let user_id = match get_current_user_id(&http_req, &app_state) {
        Ok(id) => id,
        Err(resp) => return resp,
    };
    let ctx = match resolve_ctx(&http_req, &app_state, &req.book_id, NOTE_DELETE_API) {
        Ok(ctx) => ctx,
        Err(resp) => return resp,
    };
    let recycle_bin_path = match get_recycle_bin_path(&user_id, &app_state) {
        Ok(path) => path,
        Err(resp) => return resp,
    };

    if !is_valid_note_name(&req.name) {
        return fail("INVALID_NOTE_NAME");
    }
    let file_name = note_file_name(&req.name);
    let note_path = ctx.note_path(&file_name);
    if !note_path.is_file() {
        return fail("NOTE_NOT_FOUND");
    }

    // 该笔记独占引用的截图随行：不带走的截图会在宽限期后被回收线程清掉，
    // 之后从回收站恢复笔记就只剩裂图。被其它笔记引用过的则留下。
    let mut exclusive: Vec<String> = {
        let content = std::fs::read_to_string(&note_path).unwrap_or_default();
        let others = crate::ebook::reading_notes::collect_referenced_assets_except(
            &ctx.notes_dir,
            &file_name,
        );
        let mine: HashSet<String> = extract_asset_refs(&content).into_iter().collect();
        mine.into_iter().filter(|n| !others.contains(n)).collect()
    };
    exclusive.sort();

    let relative = note_relative_path(&ctx.ebook_path, &ctx.book_id, &file_name);
    if let Err(code) = delete_file_with_recycle(
        &note_path,
        &relative,
        &user_id,
        recycle_bin_path.as_deref(),
        &app_state,
    ) {
        return fail(&code);
    }

    let yjs_path = note_path.with_extension("yjs");
    if yjs_path.is_file() {
        let yjs_name = format!("{}.yjs", note_title(&file_name));
        let yjs_relative = note_relative_path(&ctx.ebook_path, &ctx.book_id, &yjs_name);
        if let Err(code) = delete_file_with_recycle(
            &yjs_path,
            &yjs_relative,
            &user_id,
            recycle_bin_path.as_deref(),
            &app_state,
        ) {
            crate::error_logger::log_error(
                NOTE_DELETE_API,
                &format!("remove {} failed: {}", yjs_path.display(), code),
            );
        }
    }

    for asset in exclusive {
        let asset_path = ctx.assets_dir.join(&asset);
        if !asset_path.is_file() {
            continue;
        }
        let asset_relative = asset_relative_path(&ctx.ebook_path, &ctx.book_id, &asset);
        if let Err(code) = delete_file_with_recycle(
            &asset_path,
            &asset_relative,
            &user_id,
            recycle_bin_path.as_deref(),
            &app_state,
        ) {
            crate::error_logger::log_error(
                NOTE_DELETE_API,
                &format!("remove {} failed: {}", asset_path.display(), code),
            );
        }
    }

    HttpResponse::Ok().json(ApiResponse {
        success: true,
        fail_code: None,
    })
}

// ==================== 截图上传 ====================

/// 内容寻址：sha256 前 16 位十六进制 + 图片类型后缀。同一张图重复上传只落一份，
/// 因此上传天然幂等，且重命名笔记不需要改正文引用。
pub async fn ebook_note_asset_upload(
    mut payload: Multipart,
    http_req: HttpRequest,
    app_state: web::Data<AppState>,
) -> impl Responder {
    // 先过鉴权，再读 multipart 体
    if let Err(resp) = get_current_user_id(&http_req, &app_state) {
        return resp;
    }

    let mut book_id: Option<String> = None;
    let mut file_data: Option<Vec<u8>> = None;

    while let Some(item) = payload.next().await {
        let mut field = match item {
            Ok(f) => f,
            Err(_) => return fail("MULTIPART_PARSE_ERROR"),
        };
        let field_name = field
            .content_disposition()
            .get_name()
            .unwrap_or("")
            .to_string();
        match field_name.as_str() {
            "book_id" => {
                let mut data = Vec::new();
                while let Some(chunk) = field.next().await {
                    if let Ok(c) = chunk {
                        data.extend_from_slice(&c);
                    }
                }
                book_id = Some(String::from_utf8_lossy(&data).to_string());
            }
            "file" => {
                let mut data = Vec::new();
                while let Some(chunk) = field.next().await {
                    match chunk {
                        Ok(c) => {
                            data.extend_from_slice(&c);
                            // 单张截图压缩后 ≤ 200KB，留足余量后直接拒绝异常体积
                            if data.len() > 16 * 1024 * 1024 {
                                return fail("FILE_TOO_LARGE");
                            }
                        }
                        Err(_) => break,
                    }
                }
                file_data = Some(data);
            }
            _ => {
                while let Some(chunk) = field.next().await {
                    let _ = chunk;
                }
            }
        }
    }

    let Some(book_id) = book_id else {
        return fail("INVALID_PARAM");
    };
    let Some(bytes) = file_data else {
        return fail("INVALID_PARAM");
    };
    if bytes.is_empty() {
        return fail("INVALID_PARAM");
    }

    let ctx = match resolve_ctx(&http_req, &app_state, &book_id, ASSET_UPLOAD_API) {
        Ok(ctx) => ctx,
        Err(resp) => return resp,
    };

    let digest = Sha256::digest(&bytes);
    let hex = hex::encode(digest);
    let name = format!("{}.{}", &hex[..ASSET_STEM_LEN], detect_image_ext(&bytes));

    if let Err(e) = std::fs::create_dir_all(&ctx.assets_dir) {
        return internal_error_response(ASSET_UPLOAD_API, &e.to_string());
    }
    let target = ctx.assets_dir.join(&name);
    if !target.exists() {
        if let Err(e) = std::fs::write(&target, &bytes) {
            return internal_error_response(ASSET_UPLOAD_API, &e.to_string());
        }
    }

    HttpResponse::Ok().json(NoteNameResponse {
        success: true,
        name,
    })
}

// ==================== 截图读取（本模块唯一的 GET） ====================

#[derive(Deserialize)]
pub struct NoteAssetQuery {
    pub book_id: String,
    pub name: String,
}

/// `<img src>` 发不出 POST，只能 GET；鉴权沿用会话 Cookie（同源请求自带），
/// 因此不需要云笔记那套签名 token。
pub async fn ebook_note_asset(
    query: web::Query<NoteAssetQuery>,
    http_req: HttpRequest,
    app_state: web::Data<AppState>,
) -> impl Responder {
    // 资产名是白名单校验过的形状，先挡一道再碰文件系统
    if !is_valid_asset_name(&query.name) {
        return fail("INVALID_ASSET_NAME");
    }
    let ctx = match resolve_ctx(&http_req, &app_state, &query.book_id, ASSET_GET_API) {
        Ok(ctx) => ctx,
        Err(resp) => return resp,
    };

    let path = ctx.assets_dir.join(&query.name);
    if !path.is_file() {
        return fail("NOTE_ASSET_NOT_FOUND");
    }

    match std::fs::read(&path) {
        Ok(data) => HttpResponse::Ok()
            .content_type(asset_content_type(&query.name))
            .body(data),
        Err(e) => internal_error_response(ASSET_GET_API, &e.to_string()),
    }
}
