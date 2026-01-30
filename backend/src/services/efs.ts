import {
  EFSClient,
  CreateAccessPointCommand,
  DeleteAccessPointCommand,
  DescribeAccessPointsCommand,
  DescribeFileSystemsCommand,
  DescribeMountTargetsCommand,
} from '@aws-sdk/client-efs';
import { STSClient, AssumeRoleCommand } from '@aws-sdk/client-sts';
import { prisma } from '../app';
import config from '../config';

const efsClient = new EFSClient({
  region: config.AWS_REGION,
  credentials: {
    accessKeyId: config.AWS_ACCESS_KEY_ID,
    secretAccessKey: config.AWS_SECRET_ACCESS_KEY,
  },
});

const stsClient = new STSClient({
  region: config.AWS_REGION,
  credentials: {
    accessKeyId: config.AWS_ACCESS_KEY_ID,
    secretAccessKey: config.AWS_SECRET_ACCESS_KEY,
  },
});

// 10TB in bytes
const MAX_STORAGE_BYTES = 10n * 1024n * 1024n * 1024n * 1024n;

export async function provisionEfsMount(userId: string): Promise<void> {
  // Check if mount already exists
  const existingMount = await prisma.efsMount.findUnique({
    where: { userId },
  });

  if (existingMount && existingMount.status === 'active') {
    return; // Already provisioned
  }

  try {
    // Create access point for this user
    // Each user gets their own directory under the shared EFS filesystem
    const userDirPath = `/users/${userId}`;

    const createCommand = new CreateAccessPointCommand({
      FileSystemId: config.EFS_FILESYSTEM_ID,
      PosixUser: {
        Uid: 1000,
        Gid: 1000,
      },
      RootDirectory: {
        Path: userDirPath,
        CreationInfo: {
          OwnerUid: 1000,
          OwnerGid: 1000,
          Permissions: '0755',
        },
      },
      Tags: [
        { Key: 'UserId', Value: userId },
        { Key: 'Application', Value: 'Gigabytes' },
      ],
    });

    const accessPointResult = await efsClient.send(createCommand);
    const accessPointId = accessPointResult.AccessPointId!;

    // Get mount target DNS
    const mountTargetsCommand = new DescribeMountTargetsCommand({
      FileSystemId: config.EFS_FILESYSTEM_ID,
    });
    const mountTargetsResult = await efsClient.send(mountTargetsCommand);
    const mountTargetDns =
      mountTargetsResult.MountTargets?.[0]?.IpAddress ||
      `${config.EFS_FILESYSTEM_ID}.efs.${config.AWS_REGION}.amazonaws.com`;

    // Create or update EFS mount record
    if (existingMount) {
      await prisma.efsMount.update({
        where: { userId },
        data: {
          efsAccessPointId: accessPointId,
          mountTargetDns,
          status: 'active',
        },
      });
    } else {
      await prisma.efsMount.create({
        data: {
          userId,
          efsFilesystemId: config.EFS_FILESYSTEM_ID,
          efsAccessPointId: accessPointId,
          mountTargetDns,
          status: 'active',
        },
      });
    }

    console.log(`EFS mount provisioned for user ${userId}: ${accessPointId}`);
  } catch (error) {
    console.error('Failed to provision EFS mount:', error);

    // Mark as failed in database
    if (existingMount) {
      await prisma.efsMount.update({
        where: { userId },
        data: { status: 'provisioning' },
      });
    }

    throw new Error('Failed to provision storage');
  }
}

export async function suspendEfsMount(userId: string): Promise<void> {
  const efsMount = await prisma.efsMount.findUnique({
    where: { userId },
  });

  if (!efsMount) return;

  await prisma.efsMount.update({
    where: { userId },
    data: { status: 'suspended' },
  });

  console.log(`EFS mount suspended for user ${userId}`);
}

export async function reactivateEfsMount(userId: string): Promise<void> {
  const efsMount = await prisma.efsMount.findUnique({
    where: { userId },
  });

  if (!efsMount || efsMount.status === 'active') return;

  if (efsMount.status === 'deleted') {
    // Need to re-provision
    await provisionEfsMount(userId);
    return;
  }

  await prisma.efsMount.update({
    where: { userId },
    data: { status: 'active' },
  });

  console.log(`EFS mount reactivated for user ${userId}`);
}

export async function deleteEfsMount(userId: string): Promise<void> {
  const efsMount = await prisma.efsMount.findUnique({
    where: { userId },
  });

  if (!efsMount) return;

  try {
    // Delete the access point
    const deleteCommand = new DeleteAccessPointCommand({
      AccessPointId: efsMount.efsAccessPointId,
    });
    await efsClient.send(deleteCommand);

    await prisma.efsMount.update({
      where: { userId },
      data: { status: 'deleted' },
    });

    console.log(`EFS mount deleted for user ${userId}`);
  } catch (error) {
    console.error('Failed to delete EFS mount:', error);
    throw new Error('Failed to delete storage');
  }
}

export interface EfsMountCredentials {
  mountTargetDns: string;
  accessPointId: string;
  region: string;
  accessKeyId: string;
  secretAccessKey: string;
  sessionToken: string;
  expiration: Date;
}

export async function getEfsMountCredentials(userId: string): Promise<EfsMountCredentials> {
  const efsMount = await prisma.efsMount.findUnique({
    where: { userId },
  });

  if (!efsMount) {
    throw new Error('No storage provisioned');
  }

  if (efsMount.status !== 'active') {
    throw new Error(`Storage is ${efsMount.status}`);
  }

  // Generate temporary credentials using STS AssumeRole
  // In production, you'd have a specific IAM role for EFS access
  const assumeRoleCommand = new AssumeRoleCommand({
    RoleArn: `arn:aws:iam::${process.env.AWS_ACCOUNT_ID}:role/GigabytesEFSAccessRole`,
    RoleSessionName: `gigabytes-${userId}`,
    DurationSeconds: 3600, // 1 hour
    Policy: JSON.stringify({
      Version: '2012-10-17',
      Statement: [
        {
          Effect: 'Allow',
          Action: ['elasticfilesystem:ClientMount', 'elasticfilesystem:ClientWrite'],
          Resource: `arn:aws:elasticfilesystem:${config.AWS_REGION}:*:file-system/${config.EFS_FILESYSTEM_ID}`,
          Condition: {
            StringEquals: {
              'elasticfilesystem:AccessPointArn': `arn:aws:elasticfilesystem:${config.AWS_REGION}:*:access-point/${efsMount.efsAccessPointId}`,
            },
          },
        },
      ],
    }),
  });

  const stsResult = await stsClient.send(assumeRoleCommand);

  if (!stsResult.Credentials) {
    throw new Error('Failed to generate credentials');
  }

  return {
    mountTargetDns: efsMount.mountTargetDns,
    accessPointId: efsMount.efsAccessPointId,
    region: config.AWS_REGION,
    accessKeyId: stsResult.Credentials.AccessKeyId!,
    secretAccessKey: stsResult.Credentials.SecretAccessKey!,
    sessionToken: stsResult.Credentials.SessionToken!,
    expiration: stsResult.Credentials.Expiration!,
  };
}

export interface StorageUsage {
  usedBytes: bigint;
  totalBytes: bigint;
  usedPercentage: number;
}

export async function getStorageUsage(userId: string): Promise<StorageUsage> {
  const efsMount = await prisma.efsMount.findUnique({
    where: { userId },
  });

  if (!efsMount) {
    return {
      usedBytes: 0n,
      totalBytes: MAX_STORAGE_BYTES,
      usedPercentage: 0,
    };
  }

  // In production, you'd query EFS metrics or maintain a usage tracking system
  // For now, we return the stored size
  const usedBytes = efsMount.sizeBytes;
  const usedPercentage = Number((usedBytes * 10000n) / MAX_STORAGE_BYTES) / 100;

  return {
    usedBytes,
    totalBytes: MAX_STORAGE_BYTES,
    usedPercentage,
  };
}

export async function updateStorageUsage(userId: string, sizeBytes: bigint): Promise<void> {
  await prisma.efsMount.update({
    where: { userId },
    data: { sizeBytes },
  });
}

export async function getEfsStatus(): Promise<{
  filesystemId: string;
  status: string;
  sizeInBytes: number;
}> {
  const command = new DescribeFileSystemsCommand({
    FileSystemId: config.EFS_FILESYSTEM_ID,
  });

  const result = await efsClient.send(command);
  const fs = result.FileSystems?.[0];

  if (!fs) {
    throw new Error('EFS filesystem not found');
  }

  return {
    filesystemId: fs.FileSystemId!,
    status: fs.LifeCycleState!,
    sizeInBytes: fs.SizeInBytes?.Value || 0,
  };
}

export async function listUserAccessPoints(userId: string): Promise<
  Array<{
    accessPointId: string;
    rootDirectory: string;
    lifeCycleState: string;
  }>
> {
  const command = new DescribeAccessPointsCommand({
    FileSystemId: config.EFS_FILESYSTEM_ID,
  });

  const result = await efsClient.send(command);
  const accessPoints = result.AccessPoints || [];

  return accessPoints
    .filter((ap) => ap.Tags?.some((t) => t.Key === 'UserId' && t.Value === userId))
    .map((ap) => ({
      accessPointId: ap.AccessPointId!,
      rootDirectory: ap.RootDirectory?.Path || '/',
      lifeCycleState: ap.LifeCycleState!,
    }));
}
