import { Router, Response } from 'express';
import { z } from 'zod';
import { prisma } from '../app';
import { authenticateToken, AuthenticatedRequest } from '../middleware/auth';
import { changePassword, logoutAll } from '../services/auth';

export const usersRouter = Router();

// All user routes require authentication
usersRouter.use(authenticateToken);

const updateProfileSchema = z.object({
  name: z.string().min(1).max(100).optional(),
  email: z.string().email().optional(),
});

const changePasswordSchema = z.object({
  currentPassword: z.string().min(1, 'Current password is required'),
  newPassword: z.string().min(8, 'New password must be at least 8 characters'),
});

// Get current user
usersRouter.get('/me', async (req: AuthenticatedRequest, res: Response) => {
  try {
    const user = await prisma.user.findUnique({
      where: { id: req.user!.id },
      select: {
        id: true,
        email: true,
        name: true,
        emailVerified: true,
        createdAt: true,
        subscription: {
          select: {
            status: true,
            currentPeriodEnd: true,
            cancelAtPeriodEnd: true,
          },
        },
        efsMount: {
          select: {
            status: true,
            sizeBytes: true,
          },
        },
      },
    });

    if (!user) {
      res.status(404).json({ error: 'User not found' });
      return;
    }

    res.json({
      ...user,
      efsMount: user.efsMount
        ? {
            status: user.efsMount.status,
            sizeBytes: user.efsMount.sizeBytes.toString(),
            sizeMB: Math.round(Number(user.efsMount.sizeBytes) / (1024 * 1024)),
            sizeGB: Math.round(Number(user.efsMount.sizeBytes) / (1024 * 1024 * 1024) * 100) / 100,
          }
        : null,
    });
  } catch (error) {
    console.error('Get user error:', error);
    res.status(500).json({ error: 'Failed to get user' });
  }
});

// Update profile
usersRouter.patch('/me', async (req: AuthenticatedRequest, res: Response) => {
  try {
    const data = updateProfileSchema.parse(req.body);

    // Check if email is being changed and if it's already taken
    if (data.email) {
      const existingUser = await prisma.user.findUnique({
        where: { email: data.email },
      });

      if (existingUser && existingUser.id !== req.user!.id) {
        res.status(409).json({ error: 'Email already in use' });
        return;
      }
    }

    const updatedUser = await prisma.user.update({
      where: { id: req.user!.id },
      data: {
        ...(data.name && { name: data.name }),
        ...(data.email && {
          email: data.email,
          emailVerified: false, // Require re-verification on email change
        }),
      },
      select: {
        id: true,
        email: true,
        name: true,
        emailVerified: true,
        createdAt: true,
      },
    });

    res.json(updatedUser);
  } catch (error) {
    if (error instanceof z.ZodError) {
      res.status(400).json({ error: error.errors[0].message });
      return;
    }
    console.error('Update user error:', error);
    res.status(500).json({ error: 'Failed to update profile' });
  }
});

// Change password
usersRouter.patch('/me/password', async (req: AuthenticatedRequest, res: Response) => {
  try {
    const data = changePasswordSchema.parse(req.body);
    await changePassword(req.user!.id, data.currentPassword, data.newPassword);

    res.json({ message: 'Password changed successfully' });
  } catch (error) {
    if (error instanceof z.ZodError) {
      res.status(400).json({ error: error.errors[0].message });
      return;
    }
    if (error instanceof Error && error.message === 'Current password is incorrect') {
      res.status(400).json({ error: error.message });
      return;
    }
    console.error('Change password error:', error);
    res.status(500).json({ error: 'Failed to change password' });
  }
});

// Logout from all devices
usersRouter.post('/me/logout-all', async (req: AuthenticatedRequest, res: Response) => {
  try {
    await logoutAll(req.user!.id);
    res.json({ message: 'Logged out from all devices' });
  } catch (error) {
    console.error('Logout all error:', error);
    res.status(500).json({ error: 'Failed to logout from all devices' });
  }
});

// Delete account
usersRouter.delete('/me', async (req: AuthenticatedRequest, res: Response) => {
  try {
    // Check if user has active subscription
    const subscription = await prisma.subscription.findUnique({
      where: { userId: req.user!.id },
    });

    if (subscription?.status === 'active') {
      res.status(400).json({
        error: 'Please cancel your subscription before deleting your account',
      });
      return;
    }

    // Delete user (cascades to related records)
    await prisma.user.delete({
      where: { id: req.user!.id },
    });

    res.json({ message: 'Account deleted successfully' });
  } catch (error) {
    console.error('Delete account error:', error);
    res.status(500).json({ error: 'Failed to delete account' });
  }
});
