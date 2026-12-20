#!/bin/sh

set -eu

SCRIPT_DIR=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
ROOT=$(CDPATH= cd -- "$SCRIPT_DIR/.." && pwd)
DATABASE=".cloud-shell/state.db"
COUNT=25
CLEAR=0
TABLES=""

usage() {
    cat <<'EOF'
Usage: seed_demo_records.sh [options]

Options:
  --root PATH       Project root (default: repository root)
  --database PATH   SQLite database relative to root (default: .cloud-shell/state.db)
  --count NUMBER    Demo rows to insert per table (default: 25)
  --tables NAME...  Table names to seed
  --clear           Delete existing rows in selected tables first
  --help            Show this help
EOF
}

while [ "$#" -gt 0 ]; do
    case "$1" in
        --root)
            [ "$#" -ge 2 ] || { echo "Missing value for --root" >&2; exit 2; }
            ROOT=$2
            shift 2
            ;;
        --database)
            [ "$#" -ge 2 ] || { echo "Missing value for --database" >&2; exit 2; }
            DATABASE=$2
            shift 2
            ;;
        --count)
            [ "$#" -ge 2 ] || { echo "Missing value for --count" >&2; exit 2; }
            COUNT=$2
            shift 2
            ;;
        --tables)
            shift
            TABLES="$*"
            break
            ;;
        --clear)
            CLEAR=1
            shift
            ;;
        --help|-h)
            usage
            exit 0
            ;;
        *)
            echo "Unknown option: $1" >&2
            usage >&2
            exit 2
            ;;
    esac
done

case "$COUNT" in
    ''|*[!0-9]*)
        echo "--count must be a positive integer" >&2
        exit 2
        ;;
esac

if [ "$COUNT" -le 0 ]; then
    echo "--count must be greater than zero" >&2
    exit 2
fi

if [ -z "$TABLES" ]; then
    TABLES="users artists albums tracks playlists playlist_items"
fi

case "$DATABASE" in
    /*) DB_PATH=$DATABASE ;;
    *) DB_PATH=$ROOT/$DATABASE ;;
esac

mkdir -p "$(dirname "$DB_PATH")"

if ! command -v sqlite3 >/dev/null 2>&1; then
    echo "sqlite3 is required to run this script" >&2
    exit 1
fi

sqlite3 "$DB_PATH" "PRAGMA foreign_keys = ON;"

SEED_TABLES=

for TABLE in $TABLES; do
    case "$TABLE" in
        *[!A-Za-z0-9_]*) echo "Invalid table name: $TABLE" >&2; exit 2 ;;
    esac

    TABLE_EXISTS=$(sqlite3 "$DB_PATH" "SELECT COUNT(*) FROM sqlite_master WHERE type='table' AND name='$TABLE';")
    if [ "$TABLE_EXISTS" = "0" ]; then
        sqlite3 "$DB_PATH" "CREATE TABLE IF NOT EXISTS \"$TABLE\" (id TEXT PRIMARY KEY, name TEXT NOT NULL, created_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP);"
    fi

    if [ "$CLEAR" = "1" ]; then
        sqlite3 "$DB_PATH" "DELETE FROM \"$TABLE\";"
    fi

    INDEX=1
    while [ "$INDEX" -le "$COUNT" ]; do
        ID="${TABLE}-$(date +%s)-$$-${INDEX}"
        GENERATED_NAME="$(printf '%s' "$TABLE" | tr '_' ' ' | awk '{for(i=1;i<=NF;i++){sub(".",toupper(substr($i,1,1)),$i)}print}') ${INDEX}"
        INSERT_SQL="INSERT OR REPLACE INTO \"$TABLE\" ("
        VALUE_SQL=""

        for COLUMN_ROW in $(sqlite3 -separator '|' "$DB_PATH" "PRAGMA table_info(\"$TABLE\");"); do
            old_ifs=$IFS
            IFS='|'
            set -- $COLUMN_ROW
            COLUMN_NAME=$2
            IFS=$old_ifs

            if [ -z "$VALUE_SQL" ]; then
                INSERT_SQL="${INSERT_SQL}\"$COLUMN_NAME\""
            else
                INSERT_SQL="${INSERT_SQL}, \"$COLUMN_NAME\""
            fi

            case "$COLUMN_NAME" in
                id)
                    VALUE="'$ID'"
                    ;;
                name|title|display_name)
                    VALUE="'$GENERATED_NAME'"
                    ;;
                created_at|updated_at|added_at)
                    VALUE="'$(date -u +%Y-%m-%dT%H:%M:%SZ)'"
                    ;;
                email)
                    VALUE="'${TABLE}${INDEX}@example.com'"
                    ;;
                subscription_tier)
                    VALUE="'free'"
                    ;;
                is_public|explicit)
                    VALUE="$((INDEX % 2))"
                    ;;
                position|track_number|duration_seconds|file_size|debut_year)
                    VALUE="$INDEX"
                    ;;
                release_date|due_date)
                    VALUE="'2026-12-01'"
                    ;;
                description|bio|content|notes|alt_text)
                    VALUE="'Demo $TABLE $COLUMN_NAME $INDEX'"
                    ;;
                *_id)
                    VALUE="'${TABLE}-$(printf '%04d' "$INDEX")'"
                    ;;
                *)
                    VALUE="'Demo ${COLUMN_NAME} ${INDEX}'"
                    ;;
            esac

            if [ -z "$VALUE_SQL" ]; then
                VALUE_SQL="$VALUE"
            else
                VALUE_SQL="$VALUE_SQL, $VALUE"
            fi
        done

        INSERT_SQL="$INSERT_SQL) VALUES ($VALUE_SQL);"
        sqlite3 "$DB_PATH" "$INSERT_SQL"
        INDEX=$((INDEX + 1))
    done

    SEED_TABLES="$SEED_TABLES $TABLE"
done

printf 'Seeded %s records into each table:%s\n' "$COUNT" "$SEED_TABLES"
printf 'Database: %s\n' "$DB_PATH"
