#!/usr/bin/env python3

from __future__ import annotations

import argparse
import json
import sqlite3
import sys
import uuid
from datetime import date, datetime, timedelta, timezone
from pathlib import Path


DEFAULT_TABLES = [
    "users",
    "artists",
    "albums",
    "tracks",
    "playlists",
    "playlist_items",
]


def parse_args() -> argparse.Namespace:
    parser = argparse.ArgumentParser(
        description="Seed the desktop explorer database with demo records built from the example schemas."
    )
    parser.add_argument(
        "--root",
        default=str(Path(__file__).resolve().parents[1]),
        help="Project root that contains cloud.config.json and schemas/.",
    )
    parser.add_argument(
        "--database",
        default=".cloud-shell/desktop.sqlite",
        help="SQLite database path relative to --root.",
    )
    parser.add_argument(
        "--count",
        type=int,
        default=25,
        help="Number of demo rows to insert per schema table.",
    )
    parser.add_argument(
        "--tables",
        nargs="*",
        default=DEFAULT_TABLES,
        help="Optional subset of schema table names to seed.",
    )
    parser.add_argument(
        "--clear",
        action="store_true",
        help="Delete existing rows from the selected tables before seeding.",
    )
    return parser.parse_args()


def read_config(root: Path) -> dict:
    config_path = root / "cloud.config.json"
    return json.loads(config_path.read_text(encoding="utf-8"))


def schema_path_for_table(root: Path, schema_paths: list[str], table_name: str) -> Path:
    target_stem = table_name.replace("_", "").lower()
    for schema_path in schema_paths:
                path = root / schema_path
                normalized_stem = path.stem.replace(".schema", "").replace(".", "").replace("_", "").lower()
                if normalized_stem == target_stem:
                        return path
    raise SystemExit(f"No schema file found for table '{table_name}'.")


def load_schema(root: Path, schema_paths: list[str], table_name: str) -> dict:
    schema_path = schema_path_for_table(root, schema_paths, table_name)
    return json.loads(schema_path.read_text(encoding="utf-8"))


def table_columns(schema: dict) -> list[str]:
    properties = schema.get("properties") or {}
    columns = list(properties.keys())
    if "id" not in columns:
        columns.insert(0, "id")
    return columns


def sqlite_type(schema: dict, column: str) -> str:
    properties = schema.get("properties") or {}
    column_schema = properties.get(column) or {}
    return str(column_schema.get("type", "string"))


def sample_value(table_name: str, column: str, column_type: str, index: int, links: dict[str, list[str]]) -> object:
    prefix = table_name.replace("_", " ").title().replace(" ", "")

    if column == "id":
        return f"{prefix[:3].lower()}-{index:04d}-{uuid.uuid4().hex[:8]}"
    if column == "name":
        return f"{prefix} {index}"
    if column == "email":
        return f"{table_name}{index}@example.com"
    if column == "subscription_tier":
        return "premium" if index % 3 == 0 else "free"
    if column == "genre":
        return ["Jazz", "Indie", "Ambient", "Pop", "Hip-Hop"][index % 5]
    if column == "country":
        return ["US", "CA", "GB", "DE", "JP"][index % 5]
    if column == "debut_year":
        return 1990 + (index % 30)
    if column == "artist_id":
        return links.get("artists", [f"artist-{index:04d}"])[index % max(len(links.get("artists", [])), 1)]
    if column == "album_id":
        return links.get("albums", [f"album-{index:04d}"])[index % max(len(links.get("albums", [])), 1)]
    if column == "owner_user_id":
        return links.get("users", [f"user-{index:04d}"])[index % max(len(links.get("users", [])), 1)]
    if column == "playlist_id":
        return links.get("playlists", [f"playlist-{index:04d}"])[index % max(len(links.get("playlists", [])), 1)]
    if column == "track_id":
        return links.get("tracks", [f"track-{index:04d}"])[index % max(len(links.get("tracks", [])), 1)]
    if column == "description":
        return f"Demo {prefix.lower()} record {index}"
    if column == "label":
        return ["Blue Note", "Sub Pop", "Warp", "Def Jam", "Nonesuch"][index % 5]
    if column == "release_date":
        return str(date(2000 + (index % 20), (index % 12) + 1, ((index % 27) + 1)))
    if column == "cover_art_url":
        return f"https://example.com/covers/{table_name}/{index}.jpg"
    if column == "audio_url":
        return f"https://example.com/audio/{table_name}/{index}.mp3"
    if column == "is_public":
        return 1 if index % 2 == 0 else 0
    if column == "explicit":
        return 1 if index % 4 == 0 else 0
    if column == "position":
        return index + 1
    if column == "added_at":
        return (datetime.now(timezone.utc) - timedelta(days=index)).replace(microsecond=0).isoformat().replace("+00:00", "Z")

    if column_type == "integer":
        return index + 1
    if column_type == "boolean":
        return 1 if index % 2 == 0 else 0

    return f"{prefix} {column} {index}"


def ensure_table(connection: sqlite3.Connection, table_name: str, columns: list[str], schema: dict) -> None:
    column_defs = []
    for column in columns:
        if column == "id":
            column_defs.append(f'"{column}" TEXT PRIMARY KEY')
        else:
            column_defs.append(f'"{column}" TEXT NOT NULL')

    connection.execute(
        f'CREATE TABLE IF NOT EXISTS "{table_name}" ({", ".join(column_defs)})'
    )


def seed_table(connection: sqlite3.Connection, root: Path, schema_paths: list[str], table_name: str, count: int, clear: bool, links: dict[str, list[str]]) -> list[str]:
    schema = load_schema(root, schema_paths, table_name)
    columns = table_columns(schema)
    ensure_table(connection, table_name, columns, schema)

    if clear:
        connection.execute(f'DELETE FROM "{table_name}"')

    produced_ids: list[str] = []
    insert_sql = f'INSERT INTO "{table_name}" ({", ".join(f"\"{column}\"" for column in columns)}) VALUES ({", ".join("?" for _ in columns)})'

    for index in range(count):
        row = []
        for column in columns:
            row.append(sample_value(table_name, column, sqlite_type(schema, column), index, links))
        connection.execute(insert_sql, row)
        if "id" in columns:
            produced_ids.append(str(row[columns.index("id")]))

    return produced_ids


def main() -> int:
    args = parse_args()
    root = Path(args.root).resolve()
    config = read_config(root)
    schema_paths = list(config.get("schema_paths") or [])
    database_path = (root / args.database).resolve()
    database_path.parent.mkdir(parents=True, exist_ok=True)

    connection = sqlite3.connect(database_path)
    connection.execute("PRAGMA foreign_keys = ON")

    seeded_ids: dict[str, list[str]] = {}
    for table_name in args.tables:
        seeded_ids[table_name] = seed_table(connection, root, schema_paths, table_name, args.count, args.clear, seeded_ids)

    connection.commit()
    connection.close()

    print(f"Seeded {args.count} records into each table: {', '.join(args.tables)}")
    print(f"Database: {database_path}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
