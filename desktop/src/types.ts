export type ScopeTarget =
  | { kind: "global" }
  | { kind: "project"; path: string };

export type TargetConfigFile = "global" | "project_main" | "project_local";

export type ViewMode = "secrets" | "audit";

export interface RegisteredProject {
  path: string;
  name: string;
  addedAt: string;
}

export interface AppPreferences {
  projects: RegisteredProject[];
  customFnoxPath: string | null;
}

export interface SystemStatus {
  appVersion: string;
  fnoxFound: boolean;
  fnoxPath: string | null;
  fnoxVersion: string | null;
  bundledFnoxPath: string | null;
  cliInPath: boolean;
  globalConfigDir: string;
  globalConfigFile: string;
  globalConfigExists: boolean;
  defaultStorageMode: string | null;
  keychainTouchId: boolean;
  platform: string;
  error: string | null;
}

export interface InstallCliResult {
  message: string;
  status: SystemStatus;
}

export interface ProfileSummary {
  name: string;
  secretCount: number;
}

export interface ScopeOverview {
  initialized: boolean;
  activeProfile: string;
  defaultProvider: string | null;
  profiles: ProfileSummary[];
  secretCount: number;
  providerCount: number;
}

export interface ScopeBundle {
  overview: ScopeOverview;
  secrets: SecretMetadata[];
  providers: ProviderInfo[];
}

export interface SecretAttribute {
  key: string;
  value: string;
}

export interface SecretMetadata {
  key: string;
  provider: string | null;
  description: string | null;
  attributes: SecretAttribute[];
  ifMissing: string | null;
  defaultValue: string | null;
  url: string | null;
  asFile: boolean;
  envInjectable: boolean;
  sourcePath: string;
  sourceKind: string;
  isPlain: boolean;
  plainValue: string | null;
}

export interface SetSecretRequest {
  scope: ScopeTarget;
  targetFile: TargetConfigFile;
  profile: string;
  key: string;
  value: string;
  provider: string | null;
  description: string | null;
  attributes?: SecretAttribute[];
  ifMissing: string | null;
  url: string | null;
  defaultValue: string | null;
  asPlain?: boolean;
}

export interface UpdateSecretMetaRequest {
  sourcePath: string;
  profile: string;
  key: string;
  description: string | null;
  attributes?: SecretAttribute[];
  ifMissing: string | null;
  url: string | null;
}

export interface RenameSecretRequest {
  scope: ScopeTarget;
  targetFile: TargetConfigFile;
  profile: string;
  oldKey: string;
  newKey: string;
}

export interface CheckReport {
  healthy: boolean;
  summary: string;
  details: string;
}

export interface ProviderInfo {
  name: string;
  providerType: string;
  isDefault: boolean;
  sourcePath: string;
  sourceKind: string;
  fields: Record<string, string>;
  touchId: boolean;
}

export interface ProviderTestResult {
  name: string;
  success: boolean;
  message: string;
}

export interface AuditConfig {
  enabled: boolean;
  customPath: string | null;
  resolvedPath: string | null;
  globalConfigPath: string;
}

export interface AuditEntry {
  ts: string;
  command: string;
  profile: string[];
  config: string;
  secret: string;
  provider: string;
  cached: boolean;
  origin: string;
  desktopAction: string | null;
  scopeLabel: string;
}

export interface AuditQueryRequest {
  scope: ScopeTarget;
  secret: string | null;
  command: string | null;
  provider: string | null;
  limit: number | null;
}

export interface DotenvPreviewItem {
  key: string;
  alreadyExists: boolean;
}

export interface ImportDotenvRequest {
  scope: ScopeTarget;
  targetFile: TargetConfigFile;
  profile: string;
  provider: string | null;
  dotenvContent: string;
  plainKeys?: string[];
}

export interface ImportResult {
  importedCount: number;
  message: string;
}
