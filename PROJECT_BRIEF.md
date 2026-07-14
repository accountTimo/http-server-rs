# Project: hand-rolled HTTP server in Rust

## Doel
Portfolio-project om senior-niveau software engineering te laten zien (niet AI-gericht).
Bewijs dat ik snap wat er *onder* een webframework (Express/Flask/FastAPI) gebeurt door
zelf een HTTP/1.1-server te bouwen bovenop rauwe TCP-sockets, zonder HTTP-library.

## Waarom Rust
Ik ken zowel Python als Rust. Voor dit project is Rust gekozen omdat het ownership-model
je dwingt om expliciet na te denken over wie welke data mag aanraken tijdens concurrency
(meerdere clients tegelijk) — precies de kernvaardigheid die dit project moet bewijzen.
Rust staat ook hoog aangeschreven in backend/systems-vacatures.

## Regels voor dit project
- Alleen Rust's standaardbibliotheek (`std::net`, `std::io`) — geen crates zoals `hyper`,
  `actix-web`, `tokio` voor de kernfunctionaliteit. Het hele punt is de afwezigheid van
  een framework dat het al voor je doet.
- Zelf parsen: request-line, headers, routing — geen HTTP-parsing library.
- Testen met `curl` en een gewone browser (geen speciale testclient nodig).

## Locatie
`~/Documents/http-server-rs` — een `cargo new --bin` project, nog geen dependencies
in `Cargo.toml`.

## Status: wat er al staat (stap 1 van 5, werkend getest)
`src/main.rs` bevat een minimale server:
- `TcpListener::bind("127.0.0.1:7878")` opent een poort
- Voor elke inkomende connectie (`listener.incoming()`) worden de eerste 1024 bytes ruw
  gelezen en geprint (zodat je het rauwe HTTP-request van een browser/curl kan zien)
- Er wordt een hardcoded, geldige HTTP/1.1-response teruggestuurd (`200 OK`,
  `Content-Length`, `Content-Type`, body)
- Getest met `curl -v http://127.0.0.1:7878/` — werkt correct, response komt goed aan

Wat nog NIET werkt / nog niet gebouwd is:
- Geen routing (elke request krijgt hetzelfde antwoord, ongeacht method/pad)
- Geen concurrency (server verwerkt requests one-at-a-time, synchroon, blokkerend)
- Geen robuuste parsing (geen edge cases afgehandeld zoals grote bodies, chunked encoding,
  keep-alive requests met meerdere requests over dezelfde connectie)
- Geen static file serving vanaf disk

## Geplande vervolgstappen (in deze volgorde)
1. **Routing**: method + pad parsen uit de request-line, verschillende handlers per
   route (bv. `GET /` vs `GET /about` een ander antwoord laten geven)
2. **Robuustheid**: correcte handling van request-parsing edge cases
3. **Concurrency**: meerdere clients tegelijk bedienen (threads per connectie, of een
   thread-pool) — dit is het kernleerdoel van het project
4. **Static file serving**: bestanden vanaf disk serveren op basis van het aangevraagde pad
5. (optioneel, stretch) Keep-alive support, eenvoudige benchmark/load test om te laten
   zien dat de concurrency-aanpak daadwerkelijk meerdere requests parallel afhandelt

## Bredere context
Dit is een vervolgproject op een eerder Snake-DQN reinforcement-learning project
(apart, in `~/Documents/snake-rl`, staat al op GitHub). Doel van dit nieuwe project is
om een breder portfolio te laten zien: niet alleen ML, maar ook systems/backend-diepte.
Andere senior-projecten die zijn overwogen maar (nog) niet gekozen: een mini-Redis met
Raft-consensus (distributed systems, ook interessant maar aanzienlijk meer werk).
