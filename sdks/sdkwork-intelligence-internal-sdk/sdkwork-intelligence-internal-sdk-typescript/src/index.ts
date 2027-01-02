import {
  createClient as createGeneratedInternalClient,
  SdkworkIntelligenceInternalClient as SdkworkBackendClient,
} from '../generated/server-openapi/src/index';
import type { SdkworkCustomConfig as SdkworkBackendConfig } from '../generated/server-openapi/src/types/common';

export { SdkworkBackendClient, createGeneratedInternalClient };
export type { SdkworkBackendConfig };
export * from '../generated/server-openapi/src/types';
export * from '../generated/server-openapi/src/api';
export * from '../generated/server-openapi/src/http';
export * from '../generated/server-openapi/src/auth';

export function createClient(config: SdkworkBackendConfig): SdkworkBackendClient {
  return createGeneratedInternalClient(config);
}
