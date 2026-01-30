import { SESClient, SendEmailCommand } from '@aws-sdk/client-ses';
import config from '../config';

const sesClient = new SESClient({
  region: config.AWS_REGION,
  credentials: {
    accessKeyId: config.AWS_ACCESS_KEY_ID,
    secretAccessKey: config.AWS_SECRET_ACCESS_KEY,
  },
});

interface EmailOptions {
  to: string;
  subject: string;
  html: string;
  text: string;
}

async function sendEmail(options: EmailOptions): Promise<void> {
  const command = new SendEmailCommand({
    Source: config.EMAIL_FROM,
    Destination: {
      ToAddresses: [options.to],
    },
    Message: {
      Subject: {
        Data: options.subject,
        Charset: 'UTF-8',
      },
      Body: {
        Html: {
          Data: options.html,
          Charset: 'UTF-8',
        },
        Text: {
          Data: options.text,
          Charset: 'UTF-8',
        },
      },
    },
  });

  try {
    await sesClient.send(command);
  } catch (error) {
    console.error('Failed to send email:', error);
    throw new Error('Failed to send email');
  }
}

export async function sendVerificationEmail(email: string, token: string): Promise<void> {
  const verifyUrl = `${config.FRONTEND_URL}/verify-email?token=${token}`;

  await sendEmail({
    to: email,
    subject: 'Verify your Gigabytes account',
    html: `
      <!DOCTYPE html>
      <html>
      <head>
        <meta charset="utf-8">
        <meta name="viewport" content="width=device-width, initial-scale=1.0">
      </head>
      <body style="font-family: -apple-system, BlinkMacSystemFont, 'Segoe UI', Roboto, 'Helvetica Neue', Arial, sans-serif; line-height: 1.6; color: #333; max-width: 600px; margin: 0 auto; padding: 20px;">
        <div style="text-align: center; margin-bottom: 30px;">
          <h1 style="color: #2563eb; margin: 0;">Gigabytes</h1>
        </div>
        <h2>Verify your email address</h2>
        <p>Thanks for signing up for Gigabytes! Please verify your email address by clicking the button below:</p>
        <div style="text-align: center; margin: 30px 0;">
          <a href="${verifyUrl}" style="background-color: #2563eb; color: white; padding: 12px 24px; text-decoration: none; border-radius: 6px; display: inline-block; font-weight: 500;">Verify Email</a>
        </div>
        <p>Or copy and paste this link into your browser:</p>
        <p style="color: #666; word-break: break-all;">${verifyUrl}</p>
        <p>This link will expire in 24 hours.</p>
        <hr style="border: none; border-top: 1px solid #eee; margin: 30px 0;">
        <p style="color: #666; font-size: 14px;">If you didn't create a Gigabytes account, you can safely ignore this email.</p>
      </body>
      </html>
    `,
    text: `
Verify your Gigabytes account

Thanks for signing up for Gigabytes! Please verify your email address by visiting the following link:

${verifyUrl}

This link will expire in 24 hours.

If you didn't create a Gigabytes account, you can safely ignore this email.
    `.trim(),
  });
}

export async function sendPasswordResetEmail(email: string, token: string): Promise<void> {
  const resetUrl = `${config.FRONTEND_URL}/reset-password?token=${token}`;

  await sendEmail({
    to: email,
    subject: 'Reset your Gigabytes password',
    html: `
      <!DOCTYPE html>
      <html>
      <head>
        <meta charset="utf-8">
        <meta name="viewport" content="width=device-width, initial-scale=1.0">
      </head>
      <body style="font-family: -apple-system, BlinkMacSystemFont, 'Segoe UI', Roboto, 'Helvetica Neue', Arial, sans-serif; line-height: 1.6; color: #333; max-width: 600px; margin: 0 auto; padding: 20px;">
        <div style="text-align: center; margin-bottom: 30px;">
          <h1 style="color: #2563eb; margin: 0;">Gigabytes</h1>
        </div>
        <h2>Reset your password</h2>
        <p>We received a request to reset your Gigabytes password. Click the button below to choose a new password:</p>
        <div style="text-align: center; margin: 30px 0;">
          <a href="${resetUrl}" style="background-color: #2563eb; color: white; padding: 12px 24px; text-decoration: none; border-radius: 6px; display: inline-block; font-weight: 500;">Reset Password</a>
        </div>
        <p>Or copy and paste this link into your browser:</p>
        <p style="color: #666; word-break: break-all;">${resetUrl}</p>
        <p>This link will expire in 1 hour.</p>
        <hr style="border: none; border-top: 1px solid #eee; margin: 30px 0;">
        <p style="color: #666; font-size: 14px;">If you didn't request a password reset, you can safely ignore this email. Your password will remain unchanged.</p>
      </body>
      </html>
    `,
    text: `
Reset your Gigabytes password

We received a request to reset your Gigabytes password. Visit the following link to choose a new password:

${resetUrl}

This link will expire in 1 hour.

If you didn't request a password reset, you can safely ignore this email. Your password will remain unchanged.
    `.trim(),
  });
}

export async function sendSubscriptionConfirmationEmail(
  email: string,
  name: string | null
): Promise<void> {
  await sendEmail({
    to: email,
    subject: 'Welcome to Gigabytes Pro!',
    html: `
      <!DOCTYPE html>
      <html>
      <head>
        <meta charset="utf-8">
        <meta name="viewport" content="width=device-width, initial-scale=1.0">
      </head>
      <body style="font-family: -apple-system, BlinkMacSystemFont, 'Segoe UI', Roboto, 'Helvetica Neue', Arial, sans-serif; line-height: 1.6; color: #333; max-width: 600px; margin: 0 auto; padding: 20px;">
        <div style="text-align: center; margin-bottom: 30px;">
          <h1 style="color: #2563eb; margin: 0;">Gigabytes</h1>
        </div>
        <h2>Welcome to Gigabytes Pro${name ? `, ${name}` : ''}!</h2>
        <p>Your subscription is now active. Here's what you can do:</p>
        <ul>
          <li><strong>10TB of cloud storage</strong> - Securely store all your files</li>
          <li><strong>Desktop sync</strong> - Access your files from any device</li>
          <li><strong>Priority support</strong> - Get help when you need it</li>
        </ul>
        <div style="text-align: center; margin: 30px 0;">
          <a href="${config.FRONTEND_URL}/dashboard" style="background-color: #2563eb; color: white; padding: 12px 24px; text-decoration: none; border-radius: 6px; display: inline-block; font-weight: 500;">Go to Dashboard</a>
        </div>
        <p>Download the Gigabytes desktop app to get started:</p>
        <ul>
          <li><a href="${config.FRONTEND_URL}/download/windows">Windows</a></li>
          <li><a href="${config.FRONTEND_URL}/download/linux">Linux</a></li>
        </ul>
        <hr style="border: none; border-top: 1px solid #eee; margin: 30px 0;">
        <p style="color: #666; font-size: 14px;">If you have any questions, reply to this email or visit our help center.</p>
      </body>
      </html>
    `,
    text: `
Welcome to Gigabytes Pro${name ? `, ${name}` : ''}!

Your subscription is now active. Here's what you can do:

- 10TB of cloud storage - Securely store all your files
- Desktop sync - Access your files from any device
- Priority support - Get help when you need it

Go to your dashboard: ${config.FRONTEND_URL}/dashboard

Download the Gigabytes desktop app to get started:
- Windows: ${config.FRONTEND_URL}/download/windows
- Linux: ${config.FRONTEND_URL}/download/linux

If you have any questions, reply to this email or visit our help center.
    `.trim(),
  });
}

export async function sendSubscriptionCanceledEmail(
  email: string,
  endDate: Date
): Promise<void> {
  const formattedDate = endDate.toLocaleDateString('en-US', {
    year: 'numeric',
    month: 'long',
    day: 'numeric',
  });

  await sendEmail({
    to: email,
    subject: 'Your Gigabytes subscription has been canceled',
    html: `
      <!DOCTYPE html>
      <html>
      <head>
        <meta charset="utf-8">
        <meta name="viewport" content="width=device-width, initial-scale=1.0">
      </head>
      <body style="font-family: -apple-system, BlinkMacSystemFont, 'Segoe UI', Roboto, 'Helvetica Neue', Arial, sans-serif; line-height: 1.6; color: #333; max-width: 600px; margin: 0 auto; padding: 20px;">
        <div style="text-align: center; margin-bottom: 30px;">
          <h1 style="color: #2563eb; margin: 0;">Gigabytes</h1>
        </div>
        <h2>Your subscription has been canceled</h2>
        <p>We're sorry to see you go. Your Gigabytes Pro subscription will remain active until <strong>${formattedDate}</strong>.</p>
        <p>After that date:</p>
        <ul>
          <li>Your storage will become read-only</li>
          <li>You'll have 30 days to download your files</li>
          <li>After 30 days, your files will be permanently deleted</li>
        </ul>
        <p>Changed your mind? You can reactivate your subscription anytime before ${formattedDate}.</p>
        <div style="text-align: center; margin: 30px 0;">
          <a href="${config.FRONTEND_URL}/subscription" style="background-color: #2563eb; color: white; padding: 12px 24px; text-decoration: none; border-radius: 6px; display: inline-block; font-weight: 500;">Reactivate Subscription</a>
        </div>
        <hr style="border: none; border-top: 1px solid #eee; margin: 30px 0;">
        <p style="color: #666; font-size: 14px;">We'd love to hear your feedback. Reply to this email to let us know how we can improve.</p>
      </body>
      </html>
    `,
    text: `
Your Gigabytes subscription has been canceled

We're sorry to see you go. Your Gigabytes Pro subscription will remain active until ${formattedDate}.

After that date:
- Your storage will become read-only
- You'll have 30 days to download your files
- After 30 days, your files will be permanently deleted

Changed your mind? You can reactivate your subscription anytime before ${formattedDate}.

Reactivate: ${config.FRONTEND_URL}/subscription

We'd love to hear your feedback. Reply to this email to let us know how we can improve.
    `.trim(),
  });
}
