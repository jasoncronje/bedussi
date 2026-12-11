/** The sessions store's last error, in the app's dialog. Each screen shows it while it has the focus. */

import { Dialog } from '../Dialog';

export function SessionsError({ visible, store }: { visible: boolean; store: { errorMessage: string | null; dismissError: () => void } }) {
  return (
    <Dialog
      visible={visible && store.errorMessage !== null}
      title="That didn't work"
      message={store.errorMessage}
      onDismiss={store.dismissError}
      actions={[{ title: 'OK', cancel: true, onPress: () => {} }]}
    />
  );
}
