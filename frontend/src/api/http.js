import axios from "axios";
import { frenchValidation } from "./errors";

// On appelle l'API en relatif (« /api ») : elle passe par le même port que le
// front (5173) grâce au proxy Vite, qui redirige vers le backend (8000).
// Résultat : depuis un téléphone, un seul port à joindre, pas de souci de
// pare-feu sur le port 8000.
const baseURL = import.meta.env.VITE_API_BASE_URL || "/api";

const TOKEN_KEY = "pos_auth_token";

export function getToken() {
  return localStorage.getItem(TOKEN_KEY) || "";
}

export function setToken(token) {
  if (token) localStorage.setItem(TOKEN_KEY, token);
  else localStorage.removeItem(TOKEN_KEY);
}

export const http = axios.create({
  baseURL,
  timeout: 15000,
});

// Ajoute automatiquement le jeton d'authentification sur chaque requête.
http.interceptors.request.use((config) => {
  const token = getToken();
  if (token) config.headers["Authorization"] = `Bearer ${token}`;
  return config;
});

// Sur 401 (session expirée/invalide), on purge le jeton et on renvoie au login.
http.interceptors.response.use(
  (response) => response,
  (error) => {
    const data = error?.response?.data;
    if (data && Array.isArray(data.detail)) {
      data.detail = frenchValidation(data.detail);
    }
    if (error?.response?.status === 401) {
      setToken("");
      if (window.location.pathname !== "/login") {
        window.location.assign("/login");
      }
    }
    return Promise.reject(error);
  }
);
