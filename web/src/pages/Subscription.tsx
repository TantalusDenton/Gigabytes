import { useState } from 'react';
import { useQuery, useMutation, useQueryClient } from '@tanstack/react-query';
import { useSearchParams } from 'react-router-dom';
import { api } from '../api/client';

export default function Subscription() {
  const [searchParams] = useSearchParams();
  const success = searchParams.get('success');
  const canceled = searchParams.get('canceled');

  const queryClient = useQueryClient();
  const [loading, setLoading] = useState(false);

  const { data: subscription, isLoading } = useQuery({
    queryKey: ['subscription-status'],
    queryFn: () => api.getSubscriptionStatus(),
  });

  const cancelMutation = useMutation({
    mutationFn: () => api.cancelSubscription(),
    onSuccess: () => {
      queryClient.invalidateQueries({ queryKey: ['subscription-status'] });
    },
  });

  const reactivateMutation = useMutation({
    mutationFn: () => api.reactivateSubscription(),
    onSuccess: () => {
      queryClient.invalidateQueries({ queryKey: ['subscription-status'] });
    },
  });

  const handleSubscribe = async () => {
    setLoading(true);
    try {
      const { url } = await api.createCheckoutSession();
      window.location.href = url;
    } catch (err) {
      alert(err instanceof Error ? err.message : 'Failed to start checkout');
      setLoading(false);
    }
  };

  const handleManageBilling = async () => {
    setLoading(true);
    try {
      const { url } = await api.getPortalUrl();
      window.location.href = url;
    } catch (err) {
      alert(err instanceof Error ? err.message : 'Failed to open billing portal');
      setLoading(false);
    }
  };

  const isActive = subscription?.status === 'active';
  const isPastDue = subscription?.status === 'past_due';
  const isCanceled = subscription?.status === 'canceled';
  const hasSubscription = subscription?.status !== 'none';

  return (
    <div className="space-y-8 max-w-2xl">
      <div>
        <h1 className="text-2xl font-bold text-gray-900">Subscription</h1>
        <p className="mt-1 text-gray-600">Manage your subscription and billing.</p>
      </div>

      {/* Success/canceled messages */}
      {success && (
        <div className="bg-green-50 border border-green-200 text-green-700 px-4 py-3 rounded-lg">
          Your subscription is now active! Your 10TB cloud storage is being provisioned.
        </div>
      )}
      {canceled && (
        <div className="bg-yellow-50 border border-yellow-200 text-yellow-700 px-4 py-3 rounded-lg">
          Checkout was canceled. You can subscribe anytime.
        </div>
      )}

      {/* Current plan */}
      <div className="card">
        <h2 className="text-lg font-semibold text-gray-900 mb-4">Current Plan</h2>

        {isLoading ? (
          <div className="animate-pulse space-y-3">
            <div className="h-6 bg-gray-200 rounded w-1/3"></div>
            <div className="h-4 bg-gray-200 rounded w-1/2"></div>
          </div>
        ) : !hasSubscription ? (
          <div className="space-y-4">
            <p className="text-gray-600">You don't have an active subscription.</p>
            <div className="p-6 border-2 border-primary-200 rounded-lg bg-primary-50">
              <h3 className="text-xl font-semibold text-gray-900">Gigabytes Pro</h3>
              <p className="mt-2 text-3xl font-bold text-gray-900">
                $9.99<span className="text-base font-normal text-gray-500">/month</span>
              </p>
              <ul className="mt-4 space-y-2 text-gray-600">
                <li className="flex items-center">
                  <svg className="h-5 w-5 text-green-500 mr-2" fill="currentColor" viewBox="0 0 20 20">
                    <path fillRule="evenodd" d="M16.707 5.293a1 1 0 010 1.414l-8 8a1 1 0 01-1.414 0l-4-4a1 1 0 011.414-1.414L8 12.586l7.293-7.293a1 1 0 011.414 0z" clipRule="evenodd" />
                  </svg>
                  10TB of cloud storage
                </li>
                <li className="flex items-center">
                  <svg className="h-5 w-5 text-green-500 mr-2" fill="currentColor" viewBox="0 0 20 20">
                    <path fillRule="evenodd" d="M16.707 5.293a1 1 0 010 1.414l-8 8a1 1 0 01-1.414 0l-4-4a1 1 0 011.414-1.414L8 12.586l7.293-7.293a1 1 0 011.414 0z" clipRule="evenodd" />
                  </svg>
                  Virtual drive mount on Linux & Windows
                </li>
                <li className="flex items-center">
                  <svg className="h-5 w-5 text-green-500 mr-2" fill="currentColor" viewBox="0 0 20 20">
                    <path fillRule="evenodd" d="M16.707 5.293a1 1 0 010 1.414l-8 8a1 1 0 01-1.414 0l-4-4a1 1 0 011.414-1.414L8 12.586l7.293-7.293a1 1 0 011.414 0z" clipRule="evenodd" />
                  </svg>
                  Priority support
                </li>
              </ul>
              <button
                onClick={handleSubscribe}
                disabled={loading}
                className="mt-6 w-full btn-primary disabled:opacity-50"
              >
                {loading ? 'Loading...' : 'Subscribe Now'}
              </button>
            </div>
          </div>
        ) : (
          <div className="space-y-4">
            <div className="flex items-center justify-between">
              <div>
                <h3 className="text-xl font-semibold text-gray-900">Gigabytes Pro</h3>
                <p className="text-gray-600">$9.99/month</p>
              </div>
              <span
                className={`px-3 py-1 rounded-full text-sm font-medium ${
                  isActive
                    ? 'bg-green-100 text-green-800'
                    : isPastDue
                    ? 'bg-yellow-100 text-yellow-800'
                    : 'bg-red-100 text-red-800'
                }`}
              >
                {subscription?.status.replace('_', ' ')}
              </span>
            </div>

            {subscription?.currentPeriodEnd && (
              <p className="text-gray-600">
                {subscription.cancelAtPeriodEnd
                  ? `Access until ${new Date(subscription.currentPeriodEnd).toLocaleDateString()}`
                  : `Next billing date: ${new Date(subscription.currentPeriodEnd).toLocaleDateString()}`}
              </p>
            )}

            {subscription?.cancelAtPeriodEnd && (
              <div className="bg-yellow-50 border border-yellow-200 rounded-lg p-4">
                <p className="text-yellow-800">
                  Your subscription is scheduled to cancel. You'll lose access to your storage after
                  the current period ends.
                </p>
                <button
                  onClick={() => reactivateMutation.mutate()}
                  disabled={reactivateMutation.isPending}
                  className="mt-3 btn-primary"
                >
                  {reactivateMutation.isPending ? 'Reactivating...' : 'Reactivate Subscription'}
                </button>
              </div>
            )}

            <div className="pt-4 border-t border-gray-200 space-y-3">
              <button
                onClick={handleManageBilling}
                disabled={loading}
                className="w-full btn-secondary"
              >
                Manage Billing
              </button>

              {isActive && !subscription?.cancelAtPeriodEnd && (
                <button
                  onClick={() => {
                    if (confirm('Are you sure you want to cancel your subscription?')) {
                      cancelMutation.mutate();
                    }
                  }}
                  disabled={cancelMutation.isPending}
                  className="w-full text-red-600 hover:text-red-700 text-sm"
                >
                  {cancelMutation.isPending ? 'Canceling...' : 'Cancel Subscription'}
                </button>
              )}
            </div>
          </div>
        )}
      </div>

      {/* FAQ */}
      <div className="card">
        <h2 className="text-lg font-semibold text-gray-900 mb-4">FAQ</h2>
        <div className="space-y-4">
          <div>
            <h3 className="font-medium text-gray-900">What happens if I cancel?</h3>
            <p className="text-gray-600 text-sm mt-1">
              Your access continues until the end of your billing period. After that, your storage
              becomes read-only for 30 days, then files are deleted.
            </p>
          </div>
          <div>
            <h3 className="font-medium text-gray-900">Can I upgrade my storage?</h3>
            <p className="text-gray-600 text-sm mt-1">
              We currently offer a single 10TB plan. Contact support if you need more storage.
            </p>
          </div>
          <div>
            <h3 className="font-medium text-gray-900">What payment methods are accepted?</h3>
            <p className="text-gray-600 text-sm mt-1">
              We accept all major credit cards through Stripe.
            </p>
          </div>
        </div>
      </div>
    </div>
  );
}
