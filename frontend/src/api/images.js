import { http } from "./http";

export const imagesApi = {
  /**
   * Envoie un fichier image au backend et retourne son URL relative.
   * @param {File} file
   * @returns {Promise<string>} URL de l'image (ex: /uploads/xxxx.jpg)
   */
  async upload(file) {
    const formData = new FormData();
    formData.append("file", file);

    const { data } = await http.post("/products/upload-image", formData, {
      headers: { "Content-Type": "multipart/form-data" },
    });

    return data.url;
  },
};
