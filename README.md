# Caisse du Twirling Club Belfortain

Une caisse enregistreuse web pour les événements du **Twirling Club Belfortain** (galas, compétitions) : on vend les produits de la buvette, le ticket sort sur une imprimante thermique et les ventes alimentent un tableau de bord.

L'application tourne en local sur un PC, sans Internet, et s'utilise aussi depuis un téléphone connecté au même Wi-Fi (ouverture par QR code).

## Fonctionnalités

- **Caisse** : panier, validation de la commande, stock mis à jour automatiquement
- **Ticket** au format thermique 80 mm, avec le logo et le texte de l'événement, aperçu avant impression et réimpression
- **Événements** : chaque gala a ses propres produits, stocks, ventes et statistiques
- **Produits** : ajout, modification, suppression, image, tri du plus vendu au moins vendu
- **Tableau de bord** : chiffre d'affaires, nombre de commandes, ticket moyen, ventes par heure et par produit
- **Comptes** : chaque administrateur gère sa boutique et ses caissiers ; journal des impressions (qui a imprimé quoi, à quelle heure)
- **Plusieurs caisses** : une caisse principale garde la base, les caisses secondaires s’y connectent par le réseau local (recherche automatique) ; chaque caisse imprime sur sa propre imprimante (voir le guide de lancement)
- **Saisie vocale (bêta)** : dicter des produits à créer (« 3 Coca à 1 €, stock 24 ») ou la commande d’un client (« 2 Coca et 1 crêpe offerte »), avec un aperçu modifiable avant d’ajouter ; analyse par Gemini (gratuit, clé à mettre dans Paramètres)

## Lancer l'application

### Sous Windows (le plus simple)

Double-cliquez sur **`Lancer-POS.bat`** (ou directement sur **`TicketTwirling.exe`**), puis acceptez l'autorisation du pare-feu la première fois. L'application s'ouvre dans sa propre fenêtre. À la première connexion, cliquez sur **« Créer un compte admin »**.

Rien à installer : toute l'application (fenêtre, serveur, interface, impression) tient dans **`TicketTwirling.exe`** (environ 5 Mo). La fenêtre utilise WebView2, le moteur d'affichage intégré à Windows 10 et 11. Les données restent dans `backend/` (`pos.db`, `uploads/`, `.env`).

Tant que la fenêtre est ouverte, les téléphones du même Wi-Fi peuvent aussi utiliser la caisse sur http://IP-du-PC:8000 (QR code dans Paramètres). Fermer la fenêtre arrête l'application. Pour faire tourner le serveur seul, sans fenêtre : `TicketTwirling.exe --server`.

**Mise à jour** : le bouton « Mettre à jour » de la barre de titre installe la dernière version publiée dans les Releases GitHub. Il fait d'abord une copie de sécurité de la base, vérifie le fichier téléchargé, puis redémarre ; les données du PC sont conservées. Pour publier une version : augmenter `version` dans `backend/Cargo.toml`, puis lancer `Publier.bat`.

À chaque ouverture, l'application s'inscrit dans **Panneau de configuration → Programmes → Programmes et fonctionnalités** (pour l'utilisateur Windows courant, sans droits administrateur). « Désinstaller » la retire de cette liste et efface ses réglages d'affichage, puis propose de supprimer aussi `TicketTwirling.exe`. Les données de `backend/` sont toujours conservées. `TicketTwirling.exe --install` l'inscrit sans l'ouvrir.

Le guide pas à pas est dans [GUIDE-LANCEMENT.md](GUIDE-LANCEMENT.md).

### Après une modification du code

Il faut [Node.js](https://nodejs.org/) et [Rust](https://rustup.rs/). Double-cliquez sur **`Construire.bat`** : il construit l'interface, puis le serveur (l'interface est incluse dans l'exe), et remplace `TicketTwirling.exe`.

En développement, lancez le serveur (depuis `backend/`, il utilise alors `backend/pos.db`) puis l'interface avec rechargement automatique (depuis `frontend/`) :

```powershell
cargo run -- --data .
```

```powershell
npm install
npm run dev
```

L'interface est alors sur http://localhost:5173.

## Sécurité

- Mots de passe hachés (PBKDF2), connexion par jeton signé, chaque boutique ne voit que ses données
- Données reçues validées avant tout enregistrement, requêtes SQL paramétrées (aucune donnée saisie n'est collée dans une requête)
- Les anciens tickets gardent le prix du jour de la vente, même si le prix du produit change ensuite

## Technologies

- **Application** : Rust ; fenêtre native avec tao et wry (WebView2) ; serveur axum et tokio ; SQLite intégré ; tickets ESC/POS dessinés directement ; impression via le spouleur Windows
- **Interface** : Vue 3, Vuetify, Pinia, Vue Router, Chart.js, Vite

## Documentation

- [GUIDE-LANCEMENT.md](GUIDE-LANCEMENT.md) : démarrer l'application, sur PC et sur téléphone
- [DOCUMENTATION.md](DOCUMENTATION.md) : chaque fonctionnalité expliquée simplement, jusqu'au chemin complet d'une vente
