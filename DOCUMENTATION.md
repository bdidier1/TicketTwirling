# 📘 Documentation des fonctionnalités

Explication **courte et simple** de chaque fonctionnalité : ce que ça fait, comment ça marche, avec quelle techno.

---

## 1. Comptes, boutiques et rôles

- **Le principe** : chaque **administrateur** gère **sa propre boutique**, totalement séparée des autres. Une boutique = des **événements**, des **produits/stocks**, des **ventes**, et des **caissiers**.
- **Créer un compte** : sur la page de connexion, cliquez **« Créer un compte admin »**. Vous obtenez une boutique **vierge** (avec un premier événement à vous). Aucun mot de passe n'est écrit en dur.
- **Rôles** :
  - **Admin** : tout dans SA boutique — événements, produits, **et la gestion des caissiers** (créer / modifier / supprimer).
  - **Caissier** (créé par un admin) : accède aux **événements de la boutique de son admin**, encaisse et imprime. Il **ne peut pas** gérer de comptes.
- **Mot de passe** : chacun (admin ou caissier) peut changer le sien dans **Paramètres → Mon compte**.
- **Sécurité** : mots de passe **hachés** (PBKDF2, jamais lisibles), **pseudos uniques** (impossible d'en réutiliser un, même avec une autre casse), connexion par **jeton** signé. Chaque boutique ne voit que ses propres données.
- **Techno** : serveur Rust (hachage PBKDF2-SHA256, jetons signés HMAC-SHA256).

## 1bis. Journal des impressions (admin)

- **Quoi** : dans **Paramètres → Journaux**, l'admin voit **qui a imprimé quel ticket, à quelle heure et le résultat** (Confirmé / En attente / Erreur).
- **Pourquoi** : suivre l'activité quand plusieurs caissiers travaillent en même temps.

---

## 2. Événements

- **Quoi** : chaque vente appartient à un **événement** (ex. « Gala 2026 »). Chaque événement a **ses propres** produits, stocks, ventes, statistiques, et **son logo + texte** en haut du ticket.
- **Comment** : on choisit l'événement actif dans la barre du haut. Tout (produits, stats, commandes) est alors filtré sur cet événement. On gère les événements dans **Paramètres → Événements**.
- **Techno** : chaque produit/vente a un `event_id` en base ; le filtre se fait côté serveur.

---

## 3. Caisse (vendre)

- **Quoi** : on ajoute des produits au panier, on valide, le ticket s'imprime.
- **Comment** :
  - Le **panier est propre à chaque événement** (changer d'événement ne mélange pas les produits).
  - S'il y a **plusieurs articles**, on choisit : **1 ticket pour tout**, ou **1 ticket par article** (par défaut). « Par article » sort **1 ticket par unité** (2 cafés = 2 tickets).
  - À la validation : le stock baisse, la vente est enregistrée, le ticket part à l'imprimante.
- **Techno** : Vue.js (écran) + serveur Rust (enregistrement) + SQLite (stockage).

---

## 4. Impression du ticket

- **Quoi** : le ticket sort **tout seul**, sans fenêtre « Imprimer ».
- **Comment** :
  1. Le serveur fabrique le ticket en **ESC/POS** (le « langage » des imprimantes de caisse) : logo en image, nom du produit en gros, prix, date, et **coupe automatique** du papier.
  2. Il l'envoie **directement** à l'imprimante choisie, par le spouleur d'impression de Windows (en « RAW »).
  3. Il vérifie ensuite la file d'attente et renvoie le statut : **Confirmé**, **En attente**, ou **Erreur**.
- **Pourquoi comme ça** : le navigateur affiche toujours une fenêtre « Imprimer ». En passant par le serveur, on l'évite → impression **100 % automatique**.
- **Le logo** : l'image de l'événement est convertie en points noirs/blancs par le serveur pour être imprimable (formats PNG, JPG, GIF, WEBP).
- **Repli** : si aucune imprimante n'est choisie, on imprime avec la fenêtre « Imprimer » de Windows (avec aperçu).

---

## 5. Choix de l'imprimante

- **Configuration automatique** (imprimantes EPSON TM) : l'installateur ajoute un petit programme qui démarre avec Windows (`backend/src/imprimantes.rs`).
  - En **USB** : l'imprimante est ajoutée à Windows ; changée de prise USB, elle garde son nom.
  - En **Ethernet direct** (câble entre l'imprimante et le PC) : il lui donne une adresse (192.168.192.168 et suivantes), sans box ni Internet, puis la cherche sur le câble et dirige Windows vers elle. Une imprimante allumée avant le PC se choisit parfois une adresse de secours (169.254.x.x) : elle est retrouvée et utilisée telle quelle. En cas de souci : `journal.txt` dans `C:\Program Files\TicketTwirling Imprimantes`. Si le câble mène à une box, il ne fait rien.
  - Dépannage : `TicketTwirling.exe --etat-imprimantes`.

- **Quoi** : un menu déroulant montre les **vraies imprimantes branchées** au PC.
- **Comment** : le serveur demande à Windows la liste des imprimantes installées. On choisit la sienne dans **Paramètres → Configuration**.
- **Techno** : API d'impression Windows côté serveur, menu déroulant côté interface.

---

## 6. Aperçu du ticket

- **Quoi** : avant/après impression, on voit **exactement** ce qui sort, ticket par ticket.
- **Comment** : l'aperçu affiche le ticket dans un petit cadre (une « mini-page » isolée) avec le même contenu que l'impression. En mode « 1 par article », on voit **tous** les tickets.
- **Techno** : Vue.js (composant `TicketPreview`).

---

## 7. Commandes passées + réimpression

- **Quoi** : la liste de toutes les ventes de l'événement, avec filtres (n°, date, articles, total) et suppression.
- **Réimpression** : on clique « Réimprimer » → une **popup** s'ouvre, on **choisit** quel ticket (tous, récapitulatif, ou un article précis), on **voit l'aperçu**, et on clique **Imprimer**.
- **Techno** : serveur Rust (lecture des ventes) + impression serveur (mêmes outils qu'au point 4).

---

## 8. Tableau de bord (statistiques)

- **Quoi** : chiffre d'affaires, nombre de commandes, ticket moyen, ventes par jour/heure, produits les plus vendus — **pour l'événement choisi**.
- **Comment** : le serveur calcule les totaux à partir des ventes en base et l'interface les affiche en graphiques.
- **Techno** : serveur Rust (calculs) + Vue.js/graphiques (affichage).

---

## 9. La base de données

- **Quoi** : toutes les données sont dans **un seul fichier** : `backend/pos.db`.
- **Comment** : c'est une base **SQLite**. Tables principales :
  - `users` (comptes), `events` (événements),
  - `products` (produits, liés à un événement),
  - `sales` + `sale_items` (les ventes et leur détail).
- **Sauvegarde** : il suffit de **copier le fichier `pos.db`** pour tout sauvegarder.
- **Techno** : SQLite, intégré au serveur (aucune installation).

---

## En résumé (le chemin d'une vente)

```
Vous cliquez « Valider »
   → l'interface (Vue.js) envoie la commande au serveur
   → le serveur (Rust) enregistre la vente (SQLite) et baisse le stock
   → le serveur fabrique le ticket (ESC/POS) avec le logo
   → le spouleur Windows l'envoie à l'imprimante → le ticket sort et se coupe
   → l'écran affiche « Confirmé »
```
