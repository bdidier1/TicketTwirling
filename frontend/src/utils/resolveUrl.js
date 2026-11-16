// Les images (/uploads/...) passent par le même port que le front grâce au
// proxy Vite. On reste donc en chemin relatif (même origine).
const BASE = (import.meta.env.VITE_API_BASE_URL ?? "").replace(/\/api$/, "");

/**
 * Transforme une URL relative (ex: /uploads/abc.jpg) en URL absolue
 * pointant vers le backend. Les URLs http(s) et data: passent telles quelles.
 */
export function resolveImageUrl(url) {
  if (!url) return "";
  if (url.startsWith("http") || url.startsWith("data:") || url.startsWith("blob:")) return url;
  return `${BASE}${url}`;
}
