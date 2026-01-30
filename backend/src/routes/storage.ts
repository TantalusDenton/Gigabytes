import { Router, Response } from 'express';
import {
  authenticateToken,
  requireActiveSubscription,
  AuthenticatedRequest,
} from '../middleware/auth';
import { getEfsMountCredentials, getStorageUsage } from '../services/efs';

export const storageRouter = Router();

// All storage routes require authentication
storageRouter.use(authenticateToken);

// Get EFS mount credentials (requires active subscription)
storageRouter.get(
  '/credentials',
  requireActiveSubscription,
  async (req: AuthenticatedRequest, res: Response) => {
    try {
      const credentials = await getEfsMountCredentials(req.user!.id);

      res.json({
        mountTargetDns: credentials.mountTargetDns,
        accessPointId: credentials.accessPointId,
        region: credentials.region,
        credentials: {
          accessKeyId: credentials.accessKeyId,
          secretAccessKey: credentials.secretAccessKey,
          sessionToken: credentials.sessionToken,
          expiration: credentials.expiration.toISOString(),
        },
      });
    } catch (error) {
      if (error instanceof Error) {
        if (error.message === 'No storage provisioned') {
          res.status(404).json({ error: error.message });
          return;
        }
        if (error.message.startsWith('Storage is')) {
          res.status(403).json({ error: error.message });
          return;
        }
      }
      console.error('Get credentials error:', error);
      res.status(500).json({ error: 'Failed to get storage credentials' });
    }
  }
);

// Get storage usage statistics
storageRouter.get('/usage', async (req: AuthenticatedRequest, res: Response) => {
  try {
    const usage = await getStorageUsage(req.user!.id);

    // Convert BigInt to string for JSON serialization
    res.json({
      usedBytes: usage.usedBytes.toString(),
      totalBytes: usage.totalBytes.toString(),
      usedPercentage: usage.usedPercentage,
      usedGB: Math.round(Number(usage.usedBytes) / (1024 * 1024 * 1024) * 100) / 100,
      totalGB: Math.round(Number(usage.totalBytes) / (1024 * 1024 * 1024) * 100) / 100,
      totalTB: 10,
    });
  } catch (error) {
    console.error('Get usage error:', error);
    res.status(500).json({ error: 'Failed to get storage usage' });
  }
});

// Get storage status
storageRouter.get('/status', async (req: AuthenticatedRequest, res: Response) => {
  try {
    const { prisma } = await import('../app');

    const efsMount = await prisma.efsMount.findUnique({
      where: { userId: req.user!.id },
      select: {
        status: true,
        efsAccessPointId: true,
        mountTargetDns: true,
        createdAt: true,
      },
    });

    if (!efsMount) {
      res.json({
        provisioned: false,
        status: 'not_provisioned',
      });
      return;
    }

    res.json({
      provisioned: true,
      status: efsMount.status,
      accessPointId: efsMount.efsAccessPointId,
      mountTargetDns: efsMount.mountTargetDns,
      createdAt: efsMount.createdAt.toISOString(),
    });
  } catch (error) {
    console.error('Get status error:', error);
    res.status(500).json({ error: 'Failed to get storage status' });
  }
});
