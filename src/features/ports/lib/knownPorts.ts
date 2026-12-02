/** Well-known dev-server ports. This is a *label*, not a discovery: the port is
 * still whatever the OS reported, the hint only says what usually lives there.
 * Anything not listed simply shows its bind address instead. */
const KNOWN_PORTS: Record<number, string> = {
  21: 'FTP',
  22: 'SSH',
  23: 'Telnet',
  25: 'SMTP',
  53: 'DNS',
  80: 'HTTP',
  110: 'POP3',
  143: 'IMAP',
  443: 'HTTPS',
  445: 'SMB',
  465: 'SMTPS',
  587: 'SMTP submission',
  993: 'IMAPS',
  1433: 'SQL Server',
  1521: 'Oracle',
  1883: 'MQTT',
  2181: 'ZooKeeper',
  2375: 'Docker API',
  2376: 'Docker API (TLS)',
  3000: 'dev server (Node/React)',
  3001: 'dev server',
  3306: 'MySQL / MariaDB',
  4000: 'dev server',
  4200: 'Angular dev server',
  5000: 'dev server / Flask',
  5173: 'Vite dev server',
  5432: 'PostgreSQL',
  5500: 'Live Server',
  5601: 'Kibana',
  5672: 'RabbitMQ',
  6379: 'Redis',
  8000: 'dev server / Django',
  8080: 'HTTP alt / Tomcat',
  8081: 'HTTP alt',
  8086: 'InfluxDB',
  8443: 'HTTPS alt',
  8888: 'Jupyter / PHPMyAdmin',
  9000: 'PHP-FPM / MinIO',
  9090: 'Prometheus',
  9092: 'Kafka',
  9200: 'Elasticsearch',
  9300: 'Elasticsearch transport',
  11211: 'Memcached',
  15672: 'RabbitMQ management',
  27017: 'MongoDB',
  27018: 'MongoDB shard',
  50051: 'gRPC',
};

/** One-line description of what normally listens on `port`, or null. */
export function describePort(port: number): string | null {
  return KNOWN_PORTS[port] ?? null;
}

/** `0.0.0.0` / `::` → all interfaces · loopback → localhost. */
export function describeAddress(address: string | null): string | null {
  if (!address) return null;
  const value = address.replace(/^\[|\]$/g, '');
  if (value === '0.0.0.0' || value === '::' || value === '*') return 'all interfaces';
  if (value === '127.0.0.1' || value === '::1') return 'localhost';
  return value;
}
