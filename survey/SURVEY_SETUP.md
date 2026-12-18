# Survey backend setup

The survey uses Firebase Authentication for email verification and Cloud Firestore to enforce one response per verified account. The frontend does not store a "used email" flag in the browser; Firestore permits a verified account to create its response document once and rejects edits or duplicate submissions.

## Configure Firebase

1. Create a Firebase project and keep it on the no-cost Spark plan.
2. Register a Web app in the project settings, then put its `apiKey`, `authDomain`, `projectId`, `storageBucket`, `messagingSenderId`, and `appId` into the Apps Script relay (`FIREBASE_CONFIG` in `doGet` -> `cmd=config`). The page fetches the config at runtime, so no API key is committed to the repository and GitHub secret scanning does not flag it.
3. In **Authentication → Sign-in method**, enable **Email/Password** and **Email link (passwordless sign-in)**. Keep the default setting of one account per email address.
4. In **Authentication → Settings → Authorized domains**, add `love-or-tire.github.io`.
5. Create the default Cloud Firestore database in Native mode.
6. Publish `survey/firestore.rules` to that project. With the Firebase CLI installed and authenticated from the repository root, run:

   ```sh
   firebase deploy --only firestore:rules --project YOUR_PROJECT_ID
   ```

7. Publish the repository to GitHub Pages, then test a new email address from the deployed survey URL. Confirm that the verification email returns to the survey, a valid submission appears in `surveyResponses`, and a second attempt with the same account goes to the thank-you page.

The survey asks Firebase to send an email-verification message to a new address. If that address already has an account, it sends a passwordless sign-in link instead; after sign-in, an existing response is detected and the survey is skipped. A sign-in link opened on another device asks the participant to enter the same email address again.

## No-cost limits and stored data

Firebase's current Spark limits include up to 1,000 email-verification messages per day, 5 email-link sign-in messages per day, and Firestore's free daily quota of 50,000 document reads and 20,000 document writes (with 1 GiB of stored data). There is no separate survey participant counter, but the free email and database quotas bound the actual throughput: new verified participants cannot exceed the email-verification quota. Returning participants who need a sign-in link are subject to the 5-per-day limit. Requests beyond free quotas may be blocked until quotas reset; check Firebase's current [Authentication limits](https://firebase.google.com/docs/auth/limits) and [Firestore pricing](https://firebase.google.com/docs/firestore/pricing) before launch, since provider limits can change.

Survey responses contain the answer fields and Firebase user ID, but not the email address. Firebase Authentication stores the verified email separately. Access to response documents is restricted by `survey/firestore.rules`; project owners can inspect submissions in the Firebase console.
