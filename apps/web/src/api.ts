interface VersionResponse {
  engineVersion: string;
}

function isVersionResponse(data: unknown): data is VersionResponse {
  if (typeof data !== 'object' || data === null) {
    return false;
  }
  const obj = data as Record<string, unknown>;
  return typeof obj.engineVersion === 'string';
}

export async function fetchEngineVersion(): Promise<string> {
  const response = await fetch('/api/version');
  if (!response.ok) {
    throw new Error(`Failed to fetch engine version: HTTP ${response.status.toString()}`);
  }
  const data: unknown = await response.json();
  if (!isVersionResponse(data)) {
    throw new Error('Invalid engine version response shape');
  }
  return data.engineVersion;
}
