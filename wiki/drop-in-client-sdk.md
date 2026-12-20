# Drop-In Client SDK

The api_basement drop-in SDK is a small, dependency-free JavaScript helper for static
apps that need collection CRUD, file/blob access, health checks, and optional AI
completion without implementing a backend.

The SDK is served by the daemon at:

```text
/sdk/client.js
```

It creates a global `createBasementClient` function in browsers.

## Load the SDK

Include the script before the code that creates the client:

```html
<script src="http://127.0.0.1:3000/sdk/client.js"></script>
<script>
  const db = createBasementClient({
    url: "http://127.0.0.1:3000",
    token: "your-bearer-token",
  });
</script>
```

Replace `127.0.0.1:3000` with the daemon's LAN address, Tailscale URL, Cloudflare
Tunnel URL, or any other configured public URL.

The `token` option is optional. It should be a valid bearer token when the API
requires authentication. The SDK sends it as:

```text
Authorization: Bearer <token>
```

You can generate a setup token from the repository root:

```bash
cargo run -- pair --config ./cloud.config.json
```

The desktop Pairing view can also generate setup and named app tokens.

## Create a Client

```js
const db = createBasementClient({
  url: "https://cloud.example.com",
  token: "your-bearer-token",
});
```

### Client methods

The top-level client provides:

```js
db.collection(name)
db.health()
db.aiStatus()
db.aiComplete(prompt, options)
```

`aiComplete` returns the AI proxy response and may require a configured provider
and model.

## Collection CRUD

A collection is selected by its configured schema name. For example, a file at
`schemas/tasks.schema.json` creates a `tasks` collection.

```js
const tasks = db.collection("tasks");

const records = await tasks.list();
const task = await tasks.get("task-id");

const created = await tasks.create({
  title: "Check boiler",
  done: false,
});

const updated = await tasks.update(created.id, {
  done: true,
});

await tasks.remove(created.id);
```

### `list()`

```js
const records = await tasks.list();
```

Sends:

```text
GET /api/v1/tasks
Authorization: Bearer <token>
```

Returns a JSON array.

### `get(id)`

```js
const task = await tasks.get("task-id");
```

Sends:

```text
GET /api/v1/tasks/task-id
```

Returns the record object or throws an HTTP error.

### `create(data)`

```js
const task = await tasks.create({
  title: "Check boiler",
  done: false,
  priority: 1,
});
```

Sends:

```text
POST /api/v1/tasks
Content-Type: application/json
```

The request body is the JSON record. Unknown fields are preserved when the
collection schema allows additional properties.

### `update(id, data)`

```js
const task = await tasks.update("task-id", {
  done: true,
});
```

Sends:

```text
PUT /api/v1/tasks/task-id
Content-Type: application/json
```

Updates merge with the existing record instead of replacing the whole record.
This preserves unknown fields that the app has not listed in the current schema.

### `remove(id)`

```js
await tasks.remove("task-id");
```

Sends:

```text
DELETE /api/v1/tasks/task-id
```

Returns `null` for a successful `204 No Content` response.

## JSON Validation

Each collection is validated against its JSON Schema.

When validation fails, the server reports the field path in the HTTP error:

```text
created_at: "" is not a "date-time"
```

Missing fields are reported with a message such as:

```text
Missing field: ["name"]
```

Unknown properties are preserved when the schema sets:

```json
{
  "additionalProperties": true
}
```

Use strict schemas when unknown fields should be rejected:

```json
{
  "additionalProperties": false
}
```

## File and Artwork Access

Collections with file upload support expose both:

```text
/api/v1/{collection}/{id}/file
/api/v1/{collection}/{id}/artwork
```

Both routes support `GET`, `PUT`, and `DELETE`.

### Download a file or artwork

```js
const blob = await tasks.file("task-id");
const url = URL.createObjectURL(blob);

const link = document.createElement("a");
link.href = url;
link.download = "task-file";
link.click();
URL.revokeObjectURL(url);
```

```js
const artwork = await tasks.artwork("task-id");
const url = URL.createObjectURL(artwork);

document.querySelector("#cover").src = url;
```

### Upload or replace a file

```js
const fileInput = document.querySelector("#file");
const file = fileInput.files[0];

await tasks.uploadFile("task-id", file, file.type);
```

```js
const artworkInput = document.querySelector("#artwork");
const artwork = artworkInput.files[0];

await tasks.uploadArtwork("task-id", artwork, artwork.type);
```

The SDK sends the blob as the HTTP body and the optional content type as
`Content-Type`.

If no content type is provided, it defaults to:

```text
application/octet-stream
```

### Range requests

File responses advertise range support:

```text
Accept-Ranges: bytes
```

Browsers and media clients can use byte ranges for seeking audio/video.

The server also adds an appropriate `Content-Range` and `Content-Length` for
partial responses. A complete example range is:

```text
Range: bytes=0-1023
```

## Compatibility Aliases

Compatibility routes are config-driven. They are not hardcoded collection names.

App Packs declare aliases in `compatibility_routes`:

```json
{
  "compatibility_routes": [
    {
      "alias": "tracks",
      "collection": "tracks"
    },
    {
      "alias": "playlists",
      "collection": "playlists"
    }
  ]
}
```

This mounts routes such as:

```text
GET    /api/tracks
POST   /api/tracks
GET    /api/tracks/{id}
PUT    /api/tracks/{id}
DELETE /api/tracks/{id}

GET    /api/tracks/{id}/file
PUT    /api/tracks/{id}/file
DELETE /api/tracks/{id}/file

GET    /api/tracks/{id}/artwork
PUT    /api/tracks/{id}/artwork
DELETE /api/tracks/{id}/artwork
```

`/api/{alias}/{id}/{blob}` accepts `file` and `artwork` as blob names.

An alias only works when both:

1. It is listed in `compatibility_routes`.
2. Its target collection is present in `schema_paths`.

Unknown aliases return `404 Not Found`.

## Health

```js
const health = await db.health();
```

Returns:

```json
{
  "status": "ok",
  "service": "api_basement"
}
```

The health route does not require authentication.

## AI Proxy

The AI proxy is optional and reads local configuration stored outside
`cloud.config.json`, under:

```text
.cloud-shell/ai.json
```

It supports:

- OpenAI
- Anthropic
- Ollama
- OpenAI-compatible endpoints

API keys remain on the desktop/server side and are not sent to browser code.

### Check AI status

```js
const status = await db.aiStatus();
```

Example response:

```json
{
  "configured": true,
  "provider": "ollama",
  "model": "llama3.2"
}
```

### Complete an AI prompt

```js
const result = await db.aiComplete("Create a JSON Schema for a photo library.");
console.log(result.reply);
```

The SDK sends:

```text
POST /api/ai/complete
Content-Type: application/json
Authorization: Bearer <token>
```

Example body:

```json
{
  "prompt": "Create a JSON Schema for a photo library."
}
```

You can pass provider-specific options:

```js
const result = await db.aiComplete("Summarize this API.", {
  model: "llama3.2",
});
```

Raw HTTP request:

```http
POST /api/ai/complete
Authorization: Bearer <token>
Content-Type: application/json

{
  "messages": [
    {
      "role": "user",
      "content": "Create a JSON Schema for a task collection."
    }
  ]
}
```

## Raw REST API

You do not need the SDK to use api_basement.

Collection CRUD routes:

```text
GET    /api/v1/{collection}
POST   /api/v1/{collection}
GET    /api/v1/{collection}/{id}
PUT    /api/v1/{collection}/{id}
DELETE /api/v1/{collection}/{id}
```

Blob routes:

```text
GET    /api/v1/{collection}/{id}/file
PUT    /api/v1/{collection}/{id}/file
DELETE /api/v1/{collection}/{id}/file

GET    /api/v1/{collection}/{id}/artwork
PUT    /api/v1/{collection}/{id}/artwork
DELETE /api/v1/{collection}/{id}/artwork
```

AI routes:

```text
GET  /api/ai/status
POST /api/ai/complete
```

SDK route:

```text
GET /sdk/client.js
```

## CORS

Browser apps require an allowed origin in `cloud.config.json`.

```json
{
  "cors_origins": [
    "http://localhost:5173",
    "http://127.0.0.1:5173",
    "tauri://localhost",
    "http://tauri.localhost"
  ]
}
```

The default app configuration includes local Vite and Tauri origins.

## Error Handling

The SDK throws `Error` objects for non-success HTTP responses.

```js
try {
  await db.collection("tasks").create({
    title: "Example",
  });
} catch (error) {
  console.error(error.message);
}
```

Typical HTTP status codes:

| Status | Meaning |
|---|---|
| `200` | Successful read or update |
| `201` | Record created |
| `204` | Record or blob deleted |
| `400` | Invalid JSON or metadata validation failure |
| `401` | Missing or invalid bearer token |
| `404` | Unknown collection, alias, record, or blob |
| `416` | Byte range cannot be satisfied |
| `500` | Server/storage failure |
| `502` | AI provider request failed |

## Minimal Static App Example

```html
<!doctype html>
<html>
  <body>
    <ul id="tasks"></ul>
    <script src="http://127.0.0.1:3000/sdk/client.js"></script>
    <script>
      const db = createBasementClient({
        url: "http://127.0.0.1:3000",
        token: "your-bearer-token",
      });

      const tasks = db.collection("tasks");

      async function refresh() {
        const records = await tasks.list();
        document.querySelector("#tasks").innerHTML =
          records
            .map((task) => `<li>${task.title}</li>`)
            .join("");
      }

      async function addTask() {
        await tasks.create({
          title: "Check boiler",
          done: false,
        });
        await refresh();
      }

      refresh();
    </script>
  </body>
</html>
```

## Storage and Schema Notes

- Collection names come from JSON Schema filenames.
- `schemas/tasks.schema.json` becomes the `tasks` collection.
- Records are stored as JSON in SQLite and unknown fields are preserved.
- Collection tables mirror known and discovered fields for desktop Explorer use.
- Payload files are stored in `.cloud-shell/storage/<collection>/`.
- Deleting a record can also remove related references if the schema declares
  `x-cascade-remove-from`.

## Security

- Keep API tokens and AI API keys private.
- Do not put AI API keys in static JavaScript or HTML.
- Use bearer authentication for write and AI routes.
- Restrict CORS origins in production.
- Use a LAN or private tunnel for remote access when public exposure is not needed.
