import { createElement, type ReactNode } from 'react';

interface BassapsStageProps {
  scene: 'portal-orbit' | 'status-telemetry' | 'download-package' | 'register-identity' | 'docs-archive';
  status?: string;
  caption?: string;
  interactive?: boolean;
  className?: string;
  children?: ReactNode;
}

export function BassapsStage({
  scene,
  status,
  caption,
  interactive = true,
  className,
  children,
}: BassapsStageProps) {
  return createElement(
    'bassaps-stage',
    {
      scene,
      status: status || undefined,
      caption: caption || undefined,
      interactive: interactive ? 'true' : 'false',
      className,
      'aria-hidden': 'true',
    },
    children,
  );
}
