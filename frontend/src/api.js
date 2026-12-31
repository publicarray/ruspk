// The API is on the same host unless the UI is hosted elsewhere, see README.md
const API = (import.meta.env.VITE_API_URL ?? "").replace(/\/$/, "");
// Where packages, icons and screenshots are downloaded from
const CDN = (import.meta.env.VITE_CDN_URL ?? "https://packages.synocommunity.com").replace(/\/$/, "");

export const fileUrl = (path) => `${CDN}/${path.split("/").map(encodeURIComponent).join("/")}`;

const TOKEN = "jwt";
export const isLoggedIn = () => localStorage.getItem(TOKEN) !== null;
export const logout = () => localStorage.removeItem(TOKEN);

/** Call the API. Throws an `Error` with a message for the user when it fails. */
async function request(path, { method = "GET", json, body } = {}) {
    const headers = {};
    const token = localStorage.getItem(TOKEN);
    if (token) headers.Authorization = `Bearer ${token}`;
    if (json !== undefined) {
        headers["Content-Type"] = "application/json";
        body = JSON.stringify(json);
    }
    let response;
    try {
        response = await fetch(API + path, { method, headers, body });
    } catch {
        throw new Error("The server cannot be reached.");
    }
    if (response.ok) return response.json();

    if (response.status === 401 && token && path.startsWith("/api/")) {
        // expired, password changed, or the server was restarted without a fixed JWT_SECRET
        logout();
        window.location.assign("/login");
    }
    const text = response.status < 500 ? (await response.text()).slice(0, 300) : "";
    const known = { 403: "You are not allowed to do this.", 404: "Not found." };
    throw Object.assign(new Error(known[response.status] || text || `The server reported an error (${response.status}).`), {
        status: response.status,
    });
}

export const get = (path) => request(path);
export const post = (path, json) => request(path, { method: "POST", json });
export const put = (path, json) => request(path, { method: "PUT", json });
export const del = (path) => request(path, { method: "DELETE" });
export const postFile = (path, file) => request(path, { method: "POST", body: file });

export async function login(email, password) {
    localStorage.setItem(TOKEN, await post("/login", { email, password }));
}

/** Changing the password ends all sessions, the server starts a new one. */
export async function changePassword(password, new_password) {
    localStorage.setItem(TOKEN, await post("/api/profile/password", { password, new_password }));
}

/** All results of a paginated list, for one package. */
export async function getAllOf(resource, name) {
    const size = 100;
    const rows = [];
    for (let page = 1; ; page++) {
        const batch = await get(`/api/${resource}?${new URLSearchParams({ q: name, page, size })}`);
        // the search also finds packages with similar names
        rows.push(...batch.filter((row) => row.package === name));
        if (batch.length < size) return rows;
    }
}
