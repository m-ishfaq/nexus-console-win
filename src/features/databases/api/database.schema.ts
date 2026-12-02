import { z } from 'zod';

/** Mirrors Rust `DatabaseInfo` (serde camelCase). */
export const databaseInfoSchema = z.object({
  path: z.string(),
  name: z.string(),
  sizeBytes: z.number(),
  /** null when the file could not be opened read-only. */
  tablesCount: z.number().nullable(),
  modifiedMs: z.number().nullable(),
});
export type DatabaseInfo = z.infer<typeof databaseInfoSchema>;

export const databaseListSchema = z.array(databaseInfoSchema);

export const databaseTableSchema = z.object({
  name: z.string(),
  rows: z.number().nullable(),
});
export type DatabaseTable = z.infer<typeof databaseTableSchema>;

/** Mirrors Rust `ServerDatabaseDto`. */
export const serverDatabaseSchema = z.object({
  name: z.string(),
  sizeBytes: z.number().nullable(),
});

/** Mirrors Rust `DatabaseServerDto`. */
export const databaseServerSchema = z.object({
  id: z.string(),
  label: z.string(),
  version: z.string().nullable(),
  cliPath: z.string().nullable(),
  port: z.number(),
  running: z.boolean(),
  databases: z.array(serverDatabaseSchema),
  error: z.string().nullable(),
});
export type DatabaseServer = z.infer<typeof databaseServerSchema>;

export const databaseServersSchema = z.array(databaseServerSchema);

/** Mirrors Rust `DatabaseDetailDto`. */
export const databaseDetailSchema = z.object({
  path: z.string(),
  sizeBytes: z.number(),
  sqliteVersion: z.string(),
  tables: z.array(databaseTableSchema),
});
export type DatabaseDetail = z.infer<typeof databaseDetailSchema>;

/** Mirrors Rust `ServerTableDto`. */
export const serverTableSchema = databaseTableSchema;

/** Mirrors Rust `SqlResultDto` — a statement's own output. `columns`/`rows` are
 * empty for statements that return no result set; SQLite then reports
 * `rowsAffected`. */
export const sqlResultSchema = z.object({
  columns: z.array(z.string()),
  rows: z.array(z.array(z.string().nullable())),
  rowsAffected: z.number(),
});
export type SqlResult = z.infer<typeof sqlResultSchema>;

/** Mirrors Rust `TableRowsDto` — values are strings, null for SQL NULL. */
export const tableRowsSchema = z.object({
  columns: z.array(z.string()),
  rows: z.array(z.array(z.string().nullable())),
  totalRows: z.number().nullable(),
  truncated: z.boolean(),
  /** Row offset this page started at. */
  offset: z.number(),
});
export type TableRows = z.infer<typeof tableRowsSchema>;

/** Mirrors Rust `FactDto` — engine metadata the UI only displays. */
export const factSchema = z.object({ label: z.string(), value: z.string() });
export type Fact = z.infer<typeof factSchema>;

/** Mirrors Rust `OverviewDto`. */
export const overviewSchema = z.object({ facts: z.array(factSchema) });
export type Overview = z.infer<typeof overviewSchema>;

/** Mirrors Rust `ColumnDto`. */
export const columnSchema = z.object({
  name: z.string(),
  dataType: z.string(),
  nullable: z.boolean(),
  defaultValue: z.string().nullable(),
  primaryKey: z.boolean(),
  extra: z.string().nullable(),
});
export type Column = z.infer<typeof columnSchema>;

/** Mirrors Rust `IndexDto`. */
export const indexSchema = z.object({
  name: z.string(),
  columns: z.array(z.string()),
  unique: z.boolean(),
  kind: z.string().nullable(),
});
export type TableIndex = z.infer<typeof indexSchema>;

/** Mirrors Rust `ForeignKeyDto`. */
export const foreignKeySchema = z.object({
  name: z.string().nullable(),
  fromColumns: z.array(z.string()),
  toTable: z.string(),
  toColumns: z.array(z.string()),
  onDelete: z.string().nullable(),
  onUpdate: z.string().nullable(),
});
export type ForeignKey = z.infer<typeof foreignKeySchema>;

/** Mirrors Rust `TableSchemaDto`. */
export const tableSchemaSchema = z.object({
  name: z.string(),
  columns: z.array(columnSchema),
  indexes: z.array(indexSchema),
  foreignKeys: z.array(foreignKeySchema),
  rowCount: z.number().nullable(),
  ddl: z.string().nullable(),
  facts: z.array(factSchema),
});
export type TableSchema = z.infer<typeof tableSchemaSchema>;

/** Mirrors Rust `DatabaseConnectionDto`. The password is never part of a DTO;
 * `hasPassword` only says whether the OS vault holds one. */
export const databaseConnectionSchema = z.object({
  id: z.string(),
  name: z.string(),
  engine: z.enum(['mysql', 'postgres', 'mongodb']),
  host: z.string(),
  port: z.number(),
  user: z.string(),
  database: z.string().nullable(),
  hasPassword: z.boolean(),
});
export type DatabaseConnection = z.infer<typeof databaseConnectionSchema>;
export type DatabaseConnectionEngine = DatabaseConnection['engine'];

/** What save sends. Omitting `password` keeps the stored one. */
export type DatabaseConnectionInput = {
  id?: string;
  name: string;
  engine: DatabaseConnectionEngine;
  host: string;
  port: number;
  user: string;
  database: string | null;
  password?: string;
};

/** Mirrors Rust `TransferResultDto` — one export or import that happened. */
export const transferResultSchema = z.object({
  path: z.string(),
  bytes: z.number(),
  statements: z.number(),
  destructive: z.number(),
});
export type TransferResult = z.infer<typeof transferResultSchema>;
