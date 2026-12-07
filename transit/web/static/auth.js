const TOKEN_KEY = "transit_admin_token";
const EXPIRY_KEY = "transit_admin_token_expiry";
const USER_KEY = "transit_admin_username";

export function getToken() {
  try {
    const token = localStorage.getItem(TOKEN_KEY);
    const expiry = Number(localStorage.getItem(EXPIRY_KEY) || 0);
    if (token && Date.now() < expiry) return token;
  } catch {
    // Storage may be unavailable in hardened browser profiles.
  }
  return null;
}

export function saveSession(data) {
  try {
    localStorage.setItem(TOKEN_KEY, data.access_token);
    localStorage.setItem(
      EXPIRY_KEY,
      String(Date.now() + Number(data.expires_in || 604800) * 1000),
    );
    localStorage.setItem(USER_KEY, data.username || "");
  } catch {
    // Session remains usable in-memory for the current page lifetime.
  }
  memoryToken = data.access_token;
  memoryUsername = data.username || "";
}

let memoryToken = null;
let memoryUsername = "";

export function bearerToken() {
  return getToken() || memoryToken;
}

export function currentUsername() {
  if (memoryUsername) return memoryUsername;
  try {
    return localStorage.getItem(USER_KEY) || "";
  } catch {
    return "";
  }
}

export function clearSession() {
  memoryToken = null;
  memoryUsername = "";
  try {
    localStorage.removeItem(TOKEN_KEY);
    localStorage.removeItem(EXPIRY_KEY);
    localStorage.removeItem(USER_KEY);
  } catch {
    // Ignore storage errors.
  }
}
