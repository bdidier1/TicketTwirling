import { http } from "./http";

export const usersApi = {
  list() {
    return http.get("/users");
  },
  create(payload) {
    return http.post("/users", payload);
  },
  update(id, payload) {
    return http.put(`/users/${id}`, payload);
  },
  remove(id) {
    return http.delete(`/users/${id}`);
  },
};

export const logsApi = {
  list(limit = 200) {
    return http.get("/logs", { params: { limit } });
  },
};
