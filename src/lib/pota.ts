// Uploading an activation to pota.app isn't used until POTA has approved QSOXchange: it has no public API for it yet.
// When POTA says yes, this is the one switch (with POTA_UPLOAD_ALLOWED in src-tauri/src/pota_upload.rs) for the POTA
// login in Integrations and the Upload to POTA buttons.
export const POTA_UPLOAD_ALLOWED = false;
