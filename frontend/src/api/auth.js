import { http } from "./http";

export const authApi = {
  login(username, password) {
    return http.post("/auth/login", { username, password });
  },
  register(username, password) {
    return http.post("/auth/register", { username, password });
  },
  changePassword(oldPassword, newPassword) {
    return http.post("/auth/change-password", {
      old_password: oldPassword,
      new_password: newPassword,
    });
  },
  // Création de compte encore possible ? (seulement avant le premier admin)
  setup() {
    return http.get("/auth/setup");
  },
  me() {
    return http.get("/auth/me");
  },
};

