import type { DatabaseInfo, DatabaseServer } from '../api/database.schema';

/** What the detail panel and rows dialog need to know about the clicked database.
 * A SQLite file and a server database are opened by different commands. */
export type DatabaseSelection =
  | { kind: 'sqlite'; name: string; path: string }
  | {
      kind: 'server';
      serverId: string;
      serverLabel: string;
      engine: string;
      database: string;
    };

/** One line in the unified database list, whatever it comes from. */
export type DatabaseEntry = {
  key: string;
  name: string;
  /** Display name of the engine: SQLite, MySQL, MongoDB, PostgreSQL. */
  engine: string;
  sizeBytes: number | null;
  tables: number | null;
  modifiedMs: number | null;
  /** File path, or where the server is listening. */
  source: string;
  selection: DatabaseSelection;
};

const ENGINE_LABELS: Record<string, string> = {
  mysql: 'MySQL',
  mongodb: 'MongoDB',
  postgres: 'PostgreSQL',
};

/** `MySQL / MariaDB` → MySQL; the CLI id is more precise than the label. */
export function engineLabel(server: DatabaseServer): string {
  return ENGINE_LABELS[server.id] ?? server.label.split(' / ')[0];
}

/** Servers first (already ordered by the probe), then SQLite files newest first. */
export function databaseEntries(servers: DatabaseServer[], files: DatabaseInfo[]): DatabaseEntry[] {
  const serverEntries = servers.flatMap((server) => {
    const engine = engineLabel(server);
    return server.databases.map((database) => ({
      key: `server:${server.id}:${database.name}`,
      name: database.name,
      engine,
      sizeBytes: database.sizeBytes,
      tables: null,
      modifiedMs: null,
      source: `${server.label} · localhost:${server.port}`,
      selection: {
        kind: 'server' as const,
        serverId: server.id,
        serverLabel: server.label,
        engine,
        database: database.name,
      },
    }));
  });

  const fileEntries = files.map((file) => ({
    key: `sqlite:${file.path}`,
    name: file.name,
    engine: 'SQLite',
    sizeBytes: file.sizeBytes,
    tables: file.tablesCount,
    modifiedMs: file.modifiedMs,
    source: file.path,
    selection: { kind: 'sqlite' as const, name: file.name, path: file.path },
  }));

  return [...serverEntries, ...fileEntries];
}
