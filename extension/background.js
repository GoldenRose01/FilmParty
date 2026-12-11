// Service worker: tiene la connessione WebSocket al server FilmParty,
// stima l'orologio, conserva lo stato della stanza e inoltra gli eventi
// a popup e pagine dei siti di streaming.

importScripts('lib/clock.js');
const { ClockSync } = self.FilmPartyLib;

const DEFAULT_SERVER = 'ws://localhost:8080/ws';
const PING_EVERY_MS = 20000;
const RECONNECT_MS = 3000;

const clock = new ClockSync(8);
const ports = new Set();

let ws = null;
let pingTimer = null;
let reconnectTimer = null;
let wantConnected = false;
// Stanza corrente: { code, you, members, playback, name } oppure null.
let room = null;
let lastError = null;
// Vero solo dopo una caduta della connessione mentre si era in stanza.
let pendingRejoin = false;

function log(...args) {
  // Messaggi diagnostici visibili nella console del service worker.
  console.debug('[FilmParty]', ...args);
}

async function serverUrl() {
  const { serverUrl: url } = await chrome.storage.sync.get({ serverUrl: DEFAULT_SERVER });
  return url;
}

function broadcast(msg) {
  for (const port of ports) {
    try {
      port.postMessage(msg);
    } catch (_) {
      ports.delete(port);
    }
  }
}

function statusMessage() {
  return {
    type: 'status',
    connected: ws !== null && ws.readyState === WebSocket.OPEN,
    room: room && {
      code: room.code,
      you: room.you,
      members: room.members,
    },
    error: lastError,
  };
}

function playbackMessage() {
  return {
    type: 'playback',
    playback: room ? room.playback : null,
    offset: clock.offset(),
  };
}

function pushStatus() {
  broadcast(statusMessage());
}

function pushPlayback() {
  broadcast(playbackMessage());
}

function send(obj) {
  if (ws && ws.readyState === WebSocket.OPEN) {
    ws.send(JSON.stringify(obj));
    return true;
  }
  return false;
}

let connecting = null;

/** Apre la WebSocket e risolve quando è aperta (o rifiuta se fallisce). */
function connect() {
  if (ws && ws.readyState === WebSocket.OPEN) return Promise.resolve();
  if (connecting) return connecting;
  connecting = (async () => {
    const url = await serverUrl();
    log('connessione a', url);
    await new Promise((resolve, reject) => {
      const socket = new WebSocket(url);
      ws = socket;

      socket.onopen = () => {
        lastError = null;
        clearTimeout(reconnectTimer);
        pingBurst();
        pingTimer = setInterval(sendPing, PING_EVERY_MS);
        // Dopo una riconnessione rientra nella stanza salvata.
        if (pendingRejoin && room && room.code && room.name) {
          send({ type: 'join_room', code: room.code, name: room.name });
        }
        pendingRejoin = false;
        pushStatus();
        resolve();
      };

      socket.onmessage = (event) => {
        let msg;
        try {
          msg = JSON.parse(event.data);
        } catch (_) {
          return;
        }
        handleServerMessage(msg);
      };

      socket.onclose = () => {
        clearInterval(pingTimer);
        if (ws === socket) ws = null;
        if (room && room.code) {
          pendingRejoin = true;
        } else if (room && !room.code) {
          // Creazione interrotta prima del codice: non è recuperabile.
          room = null;
          lastError = 'connessione interrotta durante la creazione';
        }
        pushStatus();
        reject(new Error('connessione chiusa'));
        if (wantConnected) {
          clearTimeout(reconnectTimer);
          reconnectTimer = setTimeout(() => connect().catch(() => {}), RECONNECT_MS);
        }
      };

      socket.onerror = () => {
        lastError = 'connessione al server non riuscita';
      };
    });
  })().finally(() => {
    connecting = null;
  });
  return connecting;
}

function disconnect() {
  wantConnected = false;
  clearTimeout(reconnectTimer);
  clearInterval(pingTimer);
  if (ws) ws.close();
  ws = null;
}

function sendPing() {
  send({ type: 'ping', client_time_ms: Date.now() });
}

function pingBurst() {
  for (let i = 0; i < 5; i++) setTimeout(sendPing, i * 200);
}

function handleServerMessage(msg) {
  switch (msg.type) {
    case 'room_created':
    case 'joined':
      room = {
        code: msg.code,
        you: msg.you,
        members: msg.members,
        playback: msg.playback,
        name: room && room.name ? room.name : null,
      };
      pingBurst();
      lastError = null;
      pushStatus();
      pushPlayback();
      break;
    case 'member_joined':
      if (room) {
        room.members = [...room.members, msg.member];
        pushStatus();
      }
      break;
    case 'member_left':
      if (room) {
        room.members = room.members.filter((m) => m.id !== msg.id);
        pushStatus();
      }
      break;
    case 'state':
      if (room) {
        room.playback = msg.playback;
        pushPlayback();
      }
      break;
    case 'pong': {
      const t3 = Date.now();
      clock.addSample(msg.client_time_ms, msg.server_time_ms, msg.server_time_ms, t3);
      break;
    }
    case 'error':
      lastError = msg.message;
      if (msg.message && msg.message.includes('stanza')) {
        room = null;
        pushPlayback();
      }
      pushStatus();
      break;
    default:
      log('messaggio sconosciuto', msg);
  }
}

async function startRoom(next, msg) {
  wantConnected = true;
  room = { ...next, you: null, members: [], playback: null };
  try {
    await connect();
    send(msg);
  } catch (_) {
    lastError = 'server non raggiungibile';
    room = null;
    pushStatus();
  }
}

function createRoom(name) {
  return startRoom({ code: null, name }, { type: 'create_room', name });
}

function joinRoom(code, name) {
  const normalized = code.trim().toUpperCase();
  return startRoom({ code: normalized, name }, { type: 'join_room', code: normalized, name });
}

function leaveRoom() {
  send({ type: 'leave' });
  room = null;
  pendingRejoin = false;
  pushStatus();
  pushPlayback();
  disconnect();
}

chrome.runtime.onConnect.addListener((port) => {
  ports.add(port);
  port.onDisconnect.addListener(() => ports.delete(port));
  port.postMessage(statusMessage());
  port.postMessage(playbackMessage());

  port.onMessage.addListener((msg) => {
    switch (msg.type) {
      // Dal popup.
      case 'create_room':
        createRoom(msg.name);
        break;
      case 'join_room':
        joinRoom(msg.code, msg.name);
        break;
      case 'leave':
        leaveRoom();
        break;
      case 'get_status':
        port.postMessage(statusMessage());
        break;
      // Dalle pagine dei siti.
      case 'local_control':
        if (room) send({ type: 'control', action: msg.action, position_ms: msg.position_ms });
        break;
      case 'get_playback':
        port.postMessage(playbackMessage());
        break;
      default:
        log('messaggio porta sconosciuto', msg);
    }
  });
});

chrome.storage.onChanged.addListener((changes, area) => {
  if (area === 'sync' && changes.serverUrl && wantConnected) {
    if (ws) ws.close();
    ws = null;
    connect().catch(() => {});
  }
});
