import { http } from "./http";

export const eventsApi = {
  list() {
    return http.get("/events");
  },
  create(payload) {
    return http.post("/events", payload);
  },
  update(id, payload) {
    return http.put(`/events/${id}`, payload);
  },
  remove(id) {
    return http.delete(`/events/${id}`);
  },
};
