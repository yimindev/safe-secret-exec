import { invoke } from "@tauri-apps/api/core";
import { open } from "@tauri-apps/plugin-dialog";
import type {
  AppPreferences,
  AuditConfig,
  AuditEntry,
  AuditQueryRequest,
  CheckReport,
  DotenvPreviewItem,
  ImportDotenvRequest,
  ImportResult,
  InstallCliResult,
  ProviderInfo,
  ProviderTestResult,
  RenameSecretRequest,
  ScopeBundle,
  ScopeOverview,
  ScopeTarget,
  SecretMetadata,
  SetSecretRequest,
  SystemStatus,
  TargetConfigFile,
  UpdateSecretMetaRequest,
} from "./types";

export const api = {
  getSystemStatus: () => invoke<SystemStatus>("get_system_status"),
  installBundledCli: () => invoke<InstallCliResult>("install_bundled_cli"),
  getPreferences: () => invoke<AppPreferences>("get_preferences"),
  updatePreferences: (preferences: AppPreferences) =>
    invoke<AppPreferences>("update_preferences", { preferences }),
  addProject: (path: string) => invoke<AppPreferences>("add_project", { path }),
  removeProject: (path: string) => invoke<AppPreferences>("remove_project", { path }),

  quickSetupGlobal: (storageMode: "age" | "keychain", touchId: boolean) =>
    invoke<string>("quick_setup_global", { storageMode, touchId }),
  enableBuiltinProvider: (
    storageMode: "age" | "keychain",
    touchId: boolean,
    setDefault: boolean,
  ) => invoke<SystemStatus>("enable_builtin_provider", { storageMode, touchId, setDefault }),
  setDefaultProvider: (sourcePath: string | null, profile: string, name: string) =>
    invoke<SystemStatus>("set_default_provider", { sourcePath, profile, name }),

  loadScopeBundle: (scope: ScopeTarget, profile: string) =>
    invoke<ScopeBundle>("load_scope_bundle", { scope, profile }),
  getScopeOverview: (scope: ScopeTarget, profile: string) =>
    invoke<ScopeOverview>("get_scope_overview", { scope, profile }),
  runCheck: (scope: ScopeTarget, profile: string) =>
    invoke<CheckReport>("run_check", { scope, profile }),

  listSecretsMetadata: (scope: ScopeTarget, profile: string) =>
    invoke<SecretMetadata[]>("list_secrets_metadata", { scope, profile }),
  setSecret: (request: SetSecretRequest) => invoke<void>("set_secret", { request }),
  updateSecretMeta: (request: UpdateSecretMetaRequest) =>
    invoke<void>("update_secret_meta", { request }),
  removeSecret: (
    scope: ScopeTarget,
    targetFile: TargetConfigFile,
    profile: string,
    key: string,
  ) => invoke<void>("remove_secret", { scope, targetFile, profile, key }),
  renameSecret: (request: RenameSecretRequest) =>
    invoke<void>("rename_secret", { request }),

  // Single-row on-demand decryption only — NEVER called during list/switch.
  revealSecret: (
    scope: ScopeTarget,
    profile: string,
    key: string,
    action: "reveal" | "copy" = "reveal",
  ) => invoke<string>("reveal_secret", { scope, profile, key, action }),

  previewDotenv: (scope: ScopeTarget, profile: string, dotenvContent: string) =>
    invoke<DotenvPreviewItem[]>("preview_dotenv", { scope, profile, dotenvContent }),
  importDotenv: (request: ImportDotenvRequest) =>
    invoke<ImportResult>("import_dotenv", { request }),

  listProviders: (scope: ScopeTarget, profile: string) =>
    invoke<ProviderInfo[]>("list_providers", { scope, profile }),
  deleteProvider: (sourcePath: string, profile: string, name: string) =>
    invoke<void>("delete_provider", { sourcePath, profile, name }),
  testProvider: (scope: ScopeTarget, profile: string, name: string) =>
    invoke<ProviderTestResult>("test_provider", { scope, profile, name }),

  getAuditConfig: () => invoke<AuditConfig>("get_audit_config"),
  saveAuditConfig: (enabled: boolean, customPath: string | null) =>
    invoke<AuditConfig>("save_audit_config", { enabled, customPath }),
  queryAuditLogs: (request: AuditQueryRequest) =>
    invoke<AuditEntry[]>("query_audit_logs", { request }),

  pickDirectory: async (): Promise<string | null> => {
    const selected = await open({
      directory: true,
      multiple: false,
      title: "选择项目目录",
    });
    return typeof selected === "string" ? selected : null;
  },
};
