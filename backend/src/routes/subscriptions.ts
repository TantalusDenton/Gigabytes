import { Router, Response } from 'express';
import { authenticateToken, AuthenticatedRequest } from '../middleware/auth';
import {
  createCheckoutSession,
  getSubscriptionStatus,
  cancelSubscription,
  reactivateSubscription,
  getCustomerPortalUrl,
} from '../services/stripe';

export const subscriptionsRouter = Router();

// All subscription routes require authentication
subscriptionsRouter.use(authenticateToken);

// Create Stripe checkout session
subscriptionsRouter.post('/create-checkout', async (req: AuthenticatedRequest, res: Response) => {
  try {
    const url = await createCheckoutSession(req.user!.id, req.user!.email);
    res.json({ url });
  } catch (error) {
    console.error('Create checkout error:', error);
    res.status(500).json({ error: 'Failed to create checkout session' });
  }
});

// Get subscription status
subscriptionsRouter.get('/status', async (req: AuthenticatedRequest, res: Response) => {
  try {
    const status = await getSubscriptionStatus(req.user!.id);

    if (!status) {
      res.json({
        status: 'none',
        currentPeriodEnd: null,
        cancelAtPeriodEnd: false,
      });
      return;
    }

    res.json(status);
  } catch (error) {
    console.error('Get subscription status error:', error);
    res.status(500).json({ error: 'Failed to get subscription status' });
  }
});

// Cancel subscription
subscriptionsRouter.post('/cancel', async (req: AuthenticatedRequest, res: Response) => {
  try {
    await cancelSubscription(req.user!.id);
    res.json({ message: 'Subscription will be canceled at the end of the billing period' });
  } catch (error) {
    if (error instanceof Error && error.message === 'No active subscription found') {
      res.status(400).json({ error: error.message });
      return;
    }
    console.error('Cancel subscription error:', error);
    res.status(500).json({ error: 'Failed to cancel subscription' });
  }
});

// Reactivate subscription (if scheduled for cancellation)
subscriptionsRouter.post('/reactivate', async (req: AuthenticatedRequest, res: Response) => {
  try {
    await reactivateSubscription(req.user!.id);
    res.json({ message: 'Subscription reactivated' });
  } catch (error) {
    if (error instanceof Error) {
      if (
        error.message === 'No subscription found' ||
        error.message === 'Subscription is not scheduled for cancellation'
      ) {
        res.status(400).json({ error: error.message });
        return;
      }
    }
    console.error('Reactivate subscription error:', error);
    res.status(500).json({ error: 'Failed to reactivate subscription' });
  }
});

// Get Stripe customer portal URL
subscriptionsRouter.get('/portal', async (req: AuthenticatedRequest, res: Response) => {
  try {
    const url = await getCustomerPortalUrl(req.user!.id);
    res.json({ url });
  } catch (error) {
    if (error instanceof Error && error.message === 'No customer found') {
      res.status(400).json({ error: error.message });
      return;
    }
    console.error('Get portal URL error:', error);
    res.status(500).json({ error: 'Failed to get customer portal URL' });
  }
});
