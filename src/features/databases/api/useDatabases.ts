import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import { ipc, ipcVoid, CMD } from '@/shared/tauri';
import { z } from 'zod';
import {
  databaseConnectionSchema,
  databaseDetailSchema,
  databaseListSchema,
  databaseServersSchema,
  overviewSchema,
  serverTableSchema,
  sqlResultSchema,
  tableRowsSchema,
  tableSchemaSchema,
  transferResultSchema,
  type DatabaseConnection,
  type DatabaseConnectionInput,
} from './database.schema';

/** Discovered SQLite files. The scan walks the user folders and opens every
 * candidate, so it is cached firmly rather than polled. */
export function useDatabases() {
  return useQuery({
    queryKey: ['database', 'list'],
    queryFn: () => ipc(CMD.DATABASE_LIST, undefined, databaseListSchema),
    staleTime: 60_000,
    retry: false,
  });
}

/** Tables and row counts for one SQLite file, read when it is selected. */
export function useDatabaseDetail(path: string | null) {
  return useQuery({
    queryKey: ['database', 'detail', path],
    queryFn: () => ipc(CMD.DATABASE_INSPECT, { path }, databaseDetailSchema),
    enabled: path != null,
    staleTime: 60_000,
    retry: false,
  });
}

/** Installed/running database servers (MySQL, MongoDB, PostgreSQL). Each probe
 * makes a TCP connect and may spawn a client CLI, so it is not polled hard. */
export function useDatabaseServers() {
  return useQuery({
    queryKey: ['database', 'servers'],
    queryFn: () => ipc(CMD.DATABASE_SERVERS, undefined, databaseServersSchema),
    staleTime: 15_000,
    refetchInterval: 30_000,
    retry: false,
  });
}

/** Tables inside a server database. Parsed by the engine's own CLI. */
export function useServerTables(serverId: string | null, database: string | null) {
  return useQuery({
    queryKey: ['database', 'server-tables', serverId, database],
    queryFn: () =>
      ipc(CMD.DATABASE_SERVER_TABLES, { serverId, database }, serverTableSchema.array()),
    enabled: serverId != null && database != null,
    staleTime: 30_000,
    retry: false,
  });
}

/** Where a database lives: a SQLite file, or one database inside a server. */
export type DatabaseTarget =
  { kind: 'sqlite'; path: string } | { kind: 'server'; serverId: string; database: string };

/** Read-only page of rows from a table inside a server database. */
export function useServerRows(
  serverId: string | null,
  database: string | null,
  table: string | null,
  limit = 100,
  offset = 0,
) {
  return useQuery({
    queryKey: ['database', 'server-rows', serverId, database, table, limit, offset],
    queryFn: () =>
      ipc(CMD.DATABASE_SERVER_ROWS, { serverId, database, table, limit, offset }, tableRowsSchema),
    enabled: serverId != null && database != null && table != null,
    staleTime: 30_000,
    retry: false,
  });
}

/** Read-only page of rows from a SQLite table. */
export function useSqliteRows(path: string | null, table: string | null, limit = 100, offset = 0) {
  return useQuery({
    queryKey: ['database', 'sqlite-rows', path, table, limit, offset],
    queryFn: () => ipc(CMD.DATABASE_SQLITE_ROWS, { path, table, limit, offset }, tableRowsSchema),
    enabled: path != null && table != null,
    staleTime: 30_000,
    retry: false,
  });
}

/** Columns, indexes, foreign keys and DDL of one table — the Structure tab. */
export function useTableSchema(target: DatabaseTarget | null, table: string | null) {
  return useQuery({
    queryKey: [
      'database',
      'schema',
      target?.kind,
      target?.kind === 'sqlite' ? target.path : target?.serverId,
      target?.kind === 'server' ? target.database : null,
      table,
    ],
    queryFn: () =>
      target?.kind === 'sqlite'
        ? ipc(CMD.DATABASE_SQLITE_SCHEMA, { path: target.path, table }, tableSchemaSchema)
        : ipc(
            CMD.DATABASE_SERVER_SCHEMA,
            {
              serverId: target?.kind === 'server' ? target.serverId : '',
              database: target?.kind === 'server' ? target.database : '',
              table,
            },
            tableSchemaSchema,
          ),
    enabled: target != null && table != null,
    staleTime: 30_000,
    retry: false,
  });
}

/** Database-level properties, as the engine reports them. */
export function useDatabaseOverview(target: DatabaseTarget | null) {
  return useQuery({
    queryKey: [
      'database',
      'overview',
      target?.kind,
      target?.kind === 'sqlite' ? target.path : target?.serverId,
      target?.kind === 'server' ? target.database : null,
    ],
    queryFn: () =>
      target?.kind === 'sqlite'
        ? ipc(CMD.DATABASE_SQLITE_OVERVIEW, { path: target.path }, overviewSchema)
        : ipc(
            CMD.DATABASE_SERVER_OVERVIEW,
            {
              serverId: target?.kind === 'server' ? target.serverId : '',
              database: target?.kind === 'server' ? target.database : '',
            },
            overviewSchema,
          ),
    enabled: target != null,
    staleTime: 30_000,
    retry: false,
  });
}

/** Run one statement. This is the write path — the Rust command asks for a
 * native confirmation when the statement can destroy data, so nothing here
 * decides whether it is allowed. Everything database-shaped is re-read after a
 * successful statement (a CREATE/ALTER changes the table list, an INSERT the
 * rows, a CREATE DATABASE the server's database list). */
export function useRunSql() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: ({ target, sql }: { target: DatabaseTarget; sql: string }) =>
      target.kind === 'sqlite'
        ? ipc(CMD.DATABASE_SQLITE_EXEC, { path: target.path, sql }, sqlResultSchema)
        : ipc(
            CMD.DATABASE_SERVER_EXEC,
            { serverId: target.serverId, database: target.database, sql },
            sqlResultSchema,
          ),
    onSuccess: () => {
      void queryClient.invalidateQueries({ queryKey: ['database'] });
    },
  });
}

export type ExportFormat = 'sql' | 'csv' | 'json';

/** Write a dump. The save dialog and the file itself are handled in Rust; a
 * `null` result means the user closed the dialog, not a failure. */
export function useExportDatabase() {
  return useMutation({
    mutationFn: ({
      target,
      table,
      format,
    }: {
      target: DatabaseTarget;
      table: string | null;
      format: ExportFormat;
    }) =>
      target.kind === 'sqlite'
        ? ipc(
            CMD.DATABASE_EXPORT_SQLITE,
            { path: target.path, table, format },
            transferResultSchema.nullable(),
          )
        : ipc(
            CMD.DATABASE_EXPORT_SERVER,
            { serverId: target.serverId, database: target.database, table, format },
            transferResultSchema.nullable(),
          ),
  });
}

/** Replay a dump file into this database. Rust scans it and confirms before a
 * single statement runs. */
export function useImportDatabase() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: ({ target }: { target: DatabaseTarget }) =>
      target.kind === 'sqlite'
        ? ipc(CMD.DATABASE_IMPORT_SQLITE, { path: target.path }, transferResultSchema.nullable())
        : ipc(
            CMD.DATABASE_IMPORT_SERVER,
            { serverId: target.serverId, database: target.database },
            transferResultSchema.nullable(),
          ),
    onSuccess: () => {
      void queryClient.invalidateQueries({ queryKey: ['database'] });
    },
  });
}

export const databaseConnectionsKey = ['database', 'connections'] as const;

/** Saved connections (hosts, users, engines). Metadata only — passwords stay in
 * the OS credential vault and never come back over IPC. */
export function useDatabaseConnections() {
  return useQuery({
    queryKey: databaseConnectionsKey,
    queryFn: () => ipc(CMD.DATABASE_CONNECTIONS, undefined, z.array(databaseConnectionSchema)),
    staleTime: 30_000,
    retry: false,
  });
}

export function useSaveDatabaseConnection() {
  const queryClient = useQueryClient();
  return useMutation({
    meta: { label: 'Saving connection' },
    mutationFn: (input: DatabaseConnectionInput): Promise<DatabaseConnection> =>
      ipc(CMD.DATABASE_CONNECTION_SAVE, { input }, databaseConnectionSchema),
    onSuccess: () => {
      void queryClient.invalidateQueries({ queryKey: databaseConnectionsKey });
    },
  });
}

/** Delete is confirmed by a native dialog raised in Rust. */
export function useDeleteDatabaseConnection() {
  const queryClient = useQueryClient();
  return useMutation({
    meta: { label: 'Deleting connection' },
    mutationFn: (id: string) => ipcVoid(CMD.DATABASE_CONNECTION_DELETE, { id }),
    onSuccess: () => {
      void queryClient.invalidateQueries({ queryKey: databaseConnectionsKey });
    },
  });
}

/** One real query with the stored credentials; resolves to the server's own
 * version string, or the client's error. */
export function useTestDatabaseConnection() {
  return useMutation({
    meta: { label: 'Testing connection' },
    mutationFn: (id: string) => ipc(CMD.DATABASE_CONNECTION_TEST, { id }, z.string()),
  });
}

export const connectionBrowseKey = (id: string) =>
  ['database', 'connections', id, 'browse'] as const;

/** Databases on a saved PostgreSQL server. */
export function useConnectionDatabases(id: string | null) {
  return useQuery({
    queryKey: [...connectionBrowseKey(id ?? ''), 'databases'],
    queryFn: () => ipc(CMD.DATABASE_CONNECTION_DATABASES, { id }, z.array(z.string())),
    enabled: id != null,
    staleTime: 60_000,
    retry: false,
  });
}

/** Tables in the `public` schema of one database on a saved connection. */
export function useConnectionTables(id: string | null, database: string | null) {
  return useQuery({
    queryKey: [...connectionBrowseKey(id ?? ''), 'tables', database],
    queryFn: () =>
      ipc(CMD.DATABASE_CONNECTION_TABLES, { id, database }, z.array(serverTableSchema)),
    enabled: id != null && database != null,
    staleTime: 30_000,
    retry: false,
  });
}

/** One page of rows, read-only. */
export function useConnectionRows(
  id: string | null,
  database: string | null,
  table: string | null,
) {
  return useQuery({
    queryKey: [...connectionBrowseKey(id ?? ''), 'rows', database, table],
    queryFn: () =>
      ipc(
        CMD.DATABASE_CONNECTION_ROWS,
        { id, database, table, limit: 100, offset: 0 },
        tableRowsSchema,
      ),
    enabled: id != null && database != null && table != null,
    retry: false,
  });
}
