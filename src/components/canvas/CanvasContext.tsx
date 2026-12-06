import { createContext, useContext } from "react";
import type {
  GraphDiagnostic,
  GraphNodeData,
  GroupView,
  Profile,
  SetupView,
  SpeedTestProgress,
} from "@/types/lumina";

export interface CanvasContextValue {
  setupsById: Map<string, SetupView>;
  profilesById: Map<string, Profile>;
  groupsById: Map<string, GroupView>;
  profilesList: Profile[];
  warpReady: boolean;
  defaultWarpHost: string;
  defaultWarpPort: number;
  speedTestProgress: SpeedTestProgress | null;
  updatingProfileIds: Set<string>;
  diagnosticsByNodeId: Map<string, GraphDiagnostic[]>;
  onPatchNodeData: (nodeId: string, data: GraphNodeData) => void;
  onConnectSetup: (setupId: string) => void;
  onDisconnectSetup: (setupId: string) => void;
  onRunGroupPolicy: (groupId: string) => void;
  onUpdateProfile: (profileId: string) => void;
  onCopyEndpoint: (endpoint: string) => void;
}

const CanvasContext = createContext<CanvasContextValue | null>(null);

export const CanvasProvider = CanvasContext.Provider;

export function useCanvasContext(): CanvasContextValue {
  const ctx = useContext(CanvasContext);
  if (!ctx) {
    throw new Error("useCanvasContext must be used within CanvasProvider");
  }
  return ctx;
}
