use beatseam_api::{LyricsDto, LyricsSourceDto, Page, PlaylistDto, RootDto, TrackDto};
use laravel::container::Inject;
use laravel::http::{File, IntoResponse, Json, NoContent, Request, Response};
use laravel::prelude::*;

use crate::api_error::ApiFailure;
use crate::auth::middleware::principal;
use crate::http::validate;
use crate::library::service::LibraryState;

pub fn file_id_from_key(key: &str) -> Result<String, ApiFailure> {
    let file_id = beatseam_api::decode_track_key(key).map_err(|_| ApiFailure::bad_request("Malformed track key"))?;
    if file_id.contains('\0') || file_id.contains('?') {
        return Err(ApiFailure::bad_request("Malformed track key"));
    }
    Ok(file_id)
}

pub async fn roots(state: Inject<LibraryState>) -> laravel::Result<Json<Vec<RootDto>>> {
    Ok(Json(crate::library::service::list_roots(&state).await?))
}

pub async fn tracks(state: Inject<LibraryState>, request: Request) -> laravel::Result<Json<Page<TrackDto>>> {
    let query = validate::parse_list_tracks_query(&request)?;
    Ok(Json(crate::library::service::list_tracks(&state, query).await?))
}

pub async fn track(
    Params(key): Params<String>,
    state: Inject<LibraryState>,
) -> laravel::Result<Json<TrackDto>> {
    let file_id = file_id_from_key(&key)?;
    let track = crate::library::service::get_track(&state, &file_id)
        .await?
        .ok_or_else(|| ApiFailure::not_found("No such track"))?;
    Ok(Json(track))
}

pub async fn stream(
    Params(key): Params<String>,
    state: Inject<LibraryState>,
) -> laravel::Result<Response> {
    let file_id = file_id_from_key(&key)?;
    let path = crate::library::service::resolve_audio_path(&state, &file_id)
        .await?
        .ok_or_else(|| ApiFailure::not_found("No such track"))?;
    Ok(File::new(path)
        .with_header("cache-control", "private, no-cache")
        .into_response())
}

pub async fn lyrics(
    Params(key): Params<String>,
    state: Inject<LibraryState>,
) -> laravel::Result<Response> {
    let file_id = file_id_from_key(&key)?;
    let lyrics: Option<LyricsDto> = crate::library::service::get_lyrics(&state, &file_id).await?;
    let lyrics = lyrics.ok_or_else(|| ApiFailure::not_found("No lyrics for this track"))?;
    Ok(Json(lyrics)
        .with_header("cache-control", "private, no-cache")
        .into_response())
}

pub async fn cover(Params(key): Params<String>, state: Inject<LibraryState>) -> laravel::Result<Response> {
    let file_id = file_id_from_key(&key)?;
    let art = crate::library::service::get_cover(&state, &file_id)
        .await?
        .ok_or_else(|| ApiFailure::not_found("No cover art"))?;
    Ok(Response::new(art.1)
        .with_header("content-type", art.0)
        .with_header("cache-control", "private, max-age=86400"))
}

pub async fn playlists(state: Inject<LibraryState>, request: Request) -> laravel::Result<Json<Vec<PlaylistDto>>> {
    let root_id = validate::query_param(&request, "rootId");
    Ok(Json(crate::library::service::list_playlists(&state, root_id).await?))
}

pub async fn playlist(
    Params(key): Params<String>,
    state: Inject<LibraryState>,
) -> laravel::Result<Json<PlaylistDto>> {
    let id = file_id_from_key(&key)?;
    let playlist = crate::library::service::get_playlist(&state, &id)
        .await?
        .ok_or_else(|| ApiFailure::not_found("No such playlist"))?;
    Ok(Json(playlist))
}

pub async fn lyrics_source(
    Params(key): Params<String>,
    state: Inject<LibraryState>,
) -> laravel::Result<Json<LyricsSourceDto>> {
    let file_id = file_id_from_key(&key)?;
    Ok(Json(crate::library::service::lyrics_source(&state, &file_id).await?))
}

pub async fn assign_lyrics(
    Params(key): Params<String>,
    state: Inject<LibraryState>,
    request: Request,
) -> laravel::Result<NoContent> {
    let file_id = file_id_from_key(&key)?;
    let input = validate::parse_lyrics_assign_request(&request)?;
    crate::library::service::assign_lyrics(&state, &file_id, input.lrc_file_id).await?;
    Ok(NoContent)
}

pub async fn save_lyrics(
    Params(key): Params<String>,
    state: Inject<LibraryState>,
    request: Request,
) -> laravel::Result<NoContent> {
    let file_id = file_id_from_key(&key)?;
    let input = validate::parse_lyrics_save_request(&request)?;
    crate::library::service::save_lyrics(&state, &file_id, input).await?;
    Ok(NoContent)
}

pub async fn report_lyrics(
    Params(key): Params<String>,
    state: Inject<LibraryState>,
    request: Request,
) -> laravel::Result<NoContent> {
    let actor = principal(&request)?;
    let file_id = file_id_from_key(&key)?;
    let reason = validate::parse_lyrics_report_request(&request)?;
    crate::library::service::report_lyrics(&state, &file_id, &actor.user.id, reason).await?;
    Ok(NoContent)
}

pub async fn lyrics_reports(
    state: Inject<LibraryState>,
) -> laravel::Result<Json<Vec<beatseam_api::LyricsReportDto>>> {
    Ok(Json(crate::library::service::list_lyrics_reports(&state).await?))
}

pub async fn resolve_lyrics_report(
    Params(id): Params<String>,
    state: Inject<LibraryState>,
) -> laravel::Result<NoContent> {
    crate::library::service::resolve_lyrics_report(&state, &id).await?;
    Ok(NoContent)
}
