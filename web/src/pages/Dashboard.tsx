import { useQuery } from '@tanstack/react-query';
import { api } from '../api/client';
import { useAuth } from '../contexts/AuthContext';
import { Link } from 'react-router-dom';

export default function Dashboard() {
  const { user } = useAuth();

  const { data: usage, isLoading: usageLoading } = useQuery({
    queryKey: ['storage-usage'],
    queryFn: () => api.getStorageUsage(),
  });

  const { data: status, isLoading: statusLoading } = useQuery({
    queryKey: ['storage-status'],
    queryFn: () => api.getStorageStatus(),
  });

  const { data: subscription } = useQuery({
    queryKey: ['subscription-status'],
    queryFn: () => api.getSubscriptionStatus(),
  });

  const formatBytes = (bytes: number) => {
    if (bytes === 0) return '0 Bytes';
    const k = 1024;
    const sizes = ['Bytes', 'KB', 'MB', 'GB', 'TB'];
    const i = Math.floor(Math.log(bytes) / Math.log(k));
    return parseFloat((bytes / Math.pow(k, i)).toFixed(2)) + ' ' + sizes[i];
  };

  return (
    <div className="space-y-8">
      {/* Welcome section */}
      <div>
        <h1 className="text-2xl font-bold text-gray-900">
          Welcome{user?.name ? `, ${user.name}` : ''}!
        </h1>
        <p className="mt-1 text-gray-600">
          Here's an overview of your Gigabytes cloud storage.
        </p>
      </div>

      {/* Status cards */}
      <div className="grid grid-cols-1 md:grid-cols-3 gap-6">
        {/* Storage usage card */}
        <div className="card">
          <h3 className="text-sm font-medium text-gray-500 uppercase tracking-wide">
            Storage Used
          </h3>
          {usageLoading ? (
            <div className="animate-pulse h-8 bg-gray-200 rounded mt-2"></div>
          ) : usage ? (
            <>
              <p className="mt-2 text-3xl font-semibold text-gray-900">
                {usage.usedGB.toFixed(2)} GB
              </p>
              <p className="text-sm text-gray-500">of {usage.totalTB} TB</p>
              <div className="mt-4">
                <div className="h-2 bg-gray-200 rounded-full overflow-hidden">
                  <div
                    className="h-full bg-primary-600 rounded-full"
                    style={{ width: `${Math.min(usage.usedPercentage, 100)}%` }}
                  ></div>
                </div>
                <p className="mt-1 text-xs text-gray-500">{usage.usedPercentage.toFixed(2)}% used</p>
              </div>
            </>
          ) : (
            <p className="mt-2 text-gray-500">No data available</p>
          )}
        </div>

        {/* Subscription status card */}
        <div className="card">
          <h3 className="text-sm font-medium text-gray-500 uppercase tracking-wide">
            Subscription
          </h3>
          {subscription ? (
            <>
              <p className="mt-2 text-3xl font-semibold text-gray-900 capitalize">
                {subscription.status === 'none' ? 'Free' : subscription.status}
              </p>
              {subscription.status === 'active' && subscription.currentPeriodEnd && (
                <p className="text-sm text-gray-500">
                  Renews {new Date(subscription.currentPeriodEnd).toLocaleDateString()}
                </p>
              )}
              {subscription.cancelAtPeriodEnd && (
                <p className="text-sm text-red-600 mt-1">Cancels at period end</p>
              )}
              {subscription.status === 'none' && (
                <Link to="/subscription" className="btn-primary inline-block mt-4">
                  Subscribe
                </Link>
              )}
            </>
          ) : (
            <div className="animate-pulse h-8 bg-gray-200 rounded mt-2"></div>
          )}
        </div>

        {/* Storage status card */}
        <div className="card">
          <h3 className="text-sm font-medium text-gray-500 uppercase tracking-wide">
            Storage Status
          </h3>
          {statusLoading ? (
            <div className="animate-pulse h-8 bg-gray-200 rounded mt-2"></div>
          ) : status ? (
            <>
              <p className="mt-2 text-3xl font-semibold text-gray-900 capitalize">
                {status.status.replace('_', ' ')}
              </p>
              {status.provisioned ? (
                <p className="text-sm text-gray-500">Storage is ready to use</p>
              ) : (
                <p className="text-sm text-gray-500">Subscribe to provision storage</p>
              )}
            </>
          ) : (
            <p className="mt-2 text-gray-500">No storage provisioned</p>
          )}
        </div>
      </div>

      {/* Quick actions */}
      <div className="card">
        <h2 className="text-lg font-semibold text-gray-900 mb-4">Get Started</h2>
        <div className="grid grid-cols-1 md:grid-cols-2 gap-4">
          <div className="p-4 border border-gray-200 rounded-lg">
            <h3 className="font-medium text-gray-900">Download Desktop Client</h3>
            <p className="text-sm text-gray-500 mt-1">
              Install the Gigabytes app to mount your cloud drive.
            </p>
            <div className="mt-3 space-x-2">
              <a
                href="/download/windows"
                className="inline-block px-3 py-1 text-sm bg-gray-100 hover:bg-gray-200 rounded"
              >
                Windows
              </a>
              <a
                href="/download/linux"
                className="inline-block px-3 py-1 text-sm bg-gray-100 hover:bg-gray-200 rounded"
              >
                Linux
              </a>
            </div>
          </div>

          <div className="p-4 border border-gray-200 rounded-lg">
            <h3 className="font-medium text-gray-900">Manage Subscription</h3>
            <p className="text-sm text-gray-500 mt-1">
              View and manage your subscription and billing.
            </p>
            <Link
              to="/subscription"
              className="inline-block mt-3 px-3 py-1 text-sm bg-gray-100 hover:bg-gray-200 rounded"
            >
              View Subscription
            </Link>
          </div>
        </div>
      </div>

      {/* Email verification warning */}
      {user && !user.emailVerified && (
        <div className="bg-yellow-50 border border-yellow-200 rounded-lg p-4">
          <div className="flex">
            <div className="flex-shrink-0">
              <svg
                className="h-5 w-5 text-yellow-400"
                viewBox="0 0 20 20"
                fill="currentColor"
              >
                <path
                  fillRule="evenodd"
                  d="M8.257 3.099c.765-1.36 2.722-1.36 3.486 0l5.58 9.92c.75 1.334-.213 2.98-1.742 2.98H4.42c-1.53 0-2.493-1.646-1.743-2.98l5.58-9.92zM11 13a1 1 0 11-2 0 1 1 0 012 0zm-1-8a1 1 0 00-1 1v3a1 1 0 002 0V6a1 1 0 00-1-1z"
                  clipRule="evenodd"
                />
              </svg>
            </div>
            <div className="ml-3">
              <h3 className="text-sm font-medium text-yellow-800">
                Email not verified
              </h3>
              <p className="mt-1 text-sm text-yellow-700">
                Please check your email and click the verification link to verify your account.
              </p>
            </div>
          </div>
        </div>
      )}
    </div>
  );
}
