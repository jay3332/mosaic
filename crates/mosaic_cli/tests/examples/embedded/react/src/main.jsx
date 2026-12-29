import { StrictMode, useState } from 'react';
import { createRoot } from 'react-dom/client';
import { Review } from './Review.jsx';

function Shop() {
  const [title, setTitle] = useState('Emma');
  const [stars, setStars] = useState(2);
  return (
    <>
      <p id="told">{stars}</p>
      <button id="title" onClick={() => setTitle('Dune')}>Another book</button>
      <Review title={title} stars={stars} onRate={setStars} />
      <button id="wrong" onClick={() => setStars('many')}>A wrong value</button>
    </>
  );
}

createRoot(document.getElementById('root')).render(<StrictMode><Shop /></StrictMode>);
