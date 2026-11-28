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

## Lancer l'application

### Sous Windows (le plus simple)

Double-cliquez sur **`Lancer-POS.bat`**, puis acceptez l'autorisation du pare-feu la première fois. Le navigateur s'ouvre sur http://localhost:8000. À la première connexion, cliquez sur **« Créer un compte admin »**.

Le guide pas à pas est dans [GUIDE-LANCEMENT.md](GUIDE-LANCEMENT.md).

### En mode développement

Serveur (depuis `backend/`) :

```powershell
python -m venv .venv
.\.venv\Scripts\Activate.ps1
pip install -r requirements.txt
Copy-Item .env.example .env
uvicorn app.main:app --reload --port 8000
```

Interface (depuis `frontend/`) :

```powershell
npm install
Copy-Item .env.example .env
npm run dev
```

L'interface est alors sur http://localhost:5173 et la documentation de l'API sur http://localhost:8000/docs.

## Sécurité

- Mots de passe hachés (PBKDF2), connexion par jeton signé, chaque boutique ne voit que ses données
- Données reçues validées avec Pydantic, base interrogée via l'ORM SQLAlchemy (aucune requête SQL écrite à la main)
- CORS limité à l'interface
- Les anciens tickets gardent le prix du jour de la vente, même si le prix du produit change ensuite

## Technologies

- **Serveur** : Python, FastAPI, SQLAlchemy, Pydantic, SQLite ou PostgreSQL
- **Interface** : Vue 3, Vuetify, Pinia, Vue Router, Chart.js, Vite

## Documentation

- [GUIDE-LANCEMENT.md](GUIDE-LANCEMENT.md) : démarrer l'application, sur PC et sur téléphone
- [DOCUMENTATION.md](DOCUMENTATION.md) : chaque fonctionnalité expliquée simplement, jusqu'au chemin complet d'une vente
