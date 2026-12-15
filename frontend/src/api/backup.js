import { http } from "./http";

export const backupApi = {
  // Copie complète de la base (administrateur).
  async download() {
    const res = await http.get("/backup", { responseType: "blob", timeout: 120000 });
    const disp = res.headers?.["content-disposition"] || "";
    const filename = /filename="([^"]+)"/.exec(disp)?.[1] || "sauvegarde-ticket-twirling.db";
    return { blob: res.data, filename };
  },
};
