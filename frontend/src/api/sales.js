import { http } from "./http";

export const salesApi = {
  checkout(payload) {
    return http.post("/sales/checkout", payload);
  },
  history(eventId) {
    return http.get("/sales/history", { params: eventId ? { event_id: eventId } : {} });
  },
  getById(id) {
    return http.get(`/sales/${id}`);
  },
  // Suppression réversible : la commande reste visible (grisée) dans l'historique.
  remove(id) {
    return http.delete(`/sales/${id}`);
  },
  restore(id) {
    return http.post(`/sales/${id}/restore`);
  },
  // Ventes d'une période avec leurs articles (exports Excel, CSV, PDF).
  exportData(eventId, start, end) {
    const params = {};
    if (eventId) params.event_id = eventId;
    if (start) params.start = start;
    if (end) params.end = end;
    return http.get("/export", { params, timeout: 60000 });
  },
};
